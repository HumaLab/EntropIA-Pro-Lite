# shellcheck shell=bash
# The only file that mutates AWS. Sourced by gate.sh after lib.sh.
# Rules: every created resource carries the run tag; every deletion first re-checks that tag;
# an AccessDenied is reported and stops the step: no fallback and no wider permission is tried.

create_iam() {
  local run=$1 dir role profile trust
  dir=$(state_dir "$run"); role=$(role_name "$run"); profile=$(profile_name "$run")
  trust="$dir/trust.json"
  cat >"$trust" <<'JSON'
{"Version":"2012-10-17","Statement":[{"Effect":"Allow","Principal":{"Service":"ec2.amazonaws.com"},"Action":"sts:AssumeRole"}]}
JSON
  local tags=("Key=$GATE_TAG_RUN,Value=$run" "Key=$GATE_TAG_OWNER_KEY,Value=$GATE_TAG_OWNER_VAL")
  log "IAM: role $role (SSM managed-instance core only) and profile $profile"
  state_set "$run" ROLE_NAME "$role"
  aws_ iam create-role --role-name "$role" --assume-role-policy-document "file://$trust" \
    --max-session-duration 3600 --description "Temporary SSM-only role for entropia gate $run" \
    --tags "${tags[@]}" --query 'Role.RoleName' --output text >/dev/null
  aws_ iam attach-role-policy --role-name "$role" --policy-arn "$GATE_SSM_POLICY_ARN"
  state_set "$run" PROFILE_NAME "$profile"
  aws_ iam create-instance-profile --instance-profile-name "$profile" --tags "${tags[@]}" \
    --query 'InstanceProfile.InstanceProfileName' --output text >/dev/null
  aws_ iam add-role-to-instance-profile --instance-profile-name "$profile" --role-name "$role"
  aws_ iam wait instance-profile-exists --instance-profile-name "$profile"
}

create_sg() {
  local run=$1 vpc sg n
  vpc=$(state_get "$run" VPC_ID)
  [[ $vpc =~ ^vpc-[0-9a-f]+$ ]] || die "default VPC id missing from state"
  sg=$(aws_ ec2 create-security-group --group-name "$(sg_name "$run")" \
    --description "entropia gate $run no inbound" --vpc-id "$vpc" \
    --tag-specifications "ResourceType=security-group,$(ec2_tags "$run")" \
    --query GroupId --output text)
  [[ $sg =~ ^sg-[0-9a-f]+$ ]] || die "unexpected security group id: $sg"
  state_set "$run" SG_ID "$sg"
  n=$(aws_ ec2 describe-security-groups --group-ids "$sg" --query 'length(SecurityGroups[0].IpPermissions)' --output text)
  [[ $n == 0 ]] || die "new security group unexpectedly has $n inbound rule(s)"
  log "SG $sg created with zero inbound rules"
}

launch_instance() {
  local run=$1 deadline dir ami subnet root sg profile ud attempt iid
  deadline=$(state_get "$run" DEADLINE_EPOCH)
  [[ $deadline =~ ^[0-9]{10}$ ]] || die "deadline missing from state"
  dir=$(state_dir "$run")
  ami=$(state_get "$run" AMI_ID); subnet=$(state_get "$run" SUBNET_ID); root=$(state_get "$run" ROOT_DEVICE)
  sg=$(state_get "$run" SG_ID); profile=$(profile_name "$run")
  [[ -n $ami && -n $subnet && -n $root && -n $sg ]] || die "launch inputs missing from state"
  ud="$dir/user-data.ps1"
  sed -e "s/@DEADLINE_EPOCH@/$deadline/g" -e "s/@RUN_ID@/$run/g" "$GATE_DIR/guest/user-data.ps1" >"$ud"
  grep -q '@[A-Z_]*@' "$ud" && die "unrendered placeholder in user data"
  for attempt in 1 2 3 4 5 6; do
    # Same client token on every attempt: a retry can never produce a second instance.
    aws_try ec2 run-instances \
      --client-token "$run" \
      --image-id "$ami" --instance-type "$GATE_INSTANCE_TYPE" --count 1 \
      --network-interfaces "DeviceIndex=0,SubnetId=$subnet,Groups=$sg,AssociatePublicIpAddress=true,DeleteOnTermination=true" \
      --iam-instance-profile "Name=$profile" \
      --instance-initiated-shutdown-behavior terminate \
      --metadata-options 'HttpTokens=required,HttpEndpoint=enabled,HttpPutResponseHopLimit=1' \
      --block-device-mappings "DeviceName=$root,Ebs={DeleteOnTermination=true,VolumeType=gp3}" \
      --tag-specifications "ResourceType=instance,$(ec2_tags "$run")" \
                           "ResourceType=volume,$(ec2_tags "$run")" \
                           "ResourceType=network-interface,$(ec2_tags "$run")" \
      --user-data "fileb://$ud" \
      --query 'Instances[0].InstanceId' --output text
    (( TRY_RC == 0 )) && break
    # IAM propagation is the only retryable refusal; a permission error is final.
    if [[ $TRY_ERR == *"Invalid IAM Instance Profile"* || $TRY_ERR == *"iamInstanceProfile.name"* ]]; then
      log "instance profile not visible to EC2 yet (attempt $attempt/6); waiting 10s"
      sleep 10
      continue
    fi
    break
  done
  (( TRY_RC == 0 )) || die "run-instances refused: $TRY_ERR"
  iid=$TRY_OUT
  [[ $iid =~ ^i-[0-9a-f]{8,17}$ ]] || die "unexpected instance id: $iid"
  state_set "$run" INSTANCE_ID "$iid"
  state_set "$run" LAUNCH_EPOCH "$(date -u +%s)"
  log "instance $iid requested; waiting for running state"
  aws_ ec2 wait instance-running --instance-ids "$iid"
  verify_launch "$run" "$iid"
}

# Positive checks that the launched instance really has the safety properties we rely on.
verify_launch() {
  local run=$1 iid=$2 v behavior imds flags tagged
  behavior=$(aws_ ec2 describe-instance-attribute --instance-id "$iid" --attribute instanceInitiatedShutdownBehavior \
    --query 'InstanceInitiatedShutdownBehavior.Value' --output text)
  [[ $behavior == terminate ]] || die "shutdown behavior is '$behavior', expected terminate"
  imds=$(aws_ ec2 describe-instances --instance-ids "$iid" --query 'Reservations[0].Instances[0].MetadataOptions.HttpTokens' --output text)
  [[ $imds == required ]] || die "IMDSv2 is not required on the instance"
  flags=$(aws_ ec2 describe-instances --instance-ids "$iid" \
    --query 'Reservations[0].Instances[0].BlockDeviceMappings[].Ebs.DeleteOnTermination' --output text)
  [[ -n $flags && $flags != *False* && $flags != *false* ]] || die "a block device is not delete-on-termination"
  v=$(aws_ ec2 describe-instances --instance-ids "$iid" --query 'Reservations[0].Instances[0].BlockDeviceMappings[].Ebs.VolumeId' --output text)
  state_set "$run" VOLUME_IDS "$(tr -s '[:space:]' ',' <<<"$v" | sed 's/,$//')"
  tagged=$(aws_ ec2 describe-instances --instance-ids "$iid" \
    --query "Reservations[0].Instances[0].Tags[?Key=='$GATE_TAG_RUN'].Value | [0]" --output text)
  [[ $tagged == "$run" ]] || die "instance does not carry the run tag"
  log "LAUNCH-VERIFIED instance=$iid type=$GATE_INSTANCE_TYPE shutdown=terminate imdsv2=required root-delete-on-termination=true volumes=$v"
}

# ---- teardown -----------------------------------------------------------------------------

td_note() { printf 'TEARDOWN %-16s %s\n' "$1" "$2"; }

teardown_run() {
  local run=$1 reason=${2:-manual} dir lockfd fails=0
  valid_run_id "$run" || die "invalid run id: $run"
  dir=$(state_dir "$run"); mkdir -p "$dir"; chmod 700 "$dir"
  exec {lockfd}>"$dir/teardown.lock"
  flock -w 900 "$lockfd" || die "could not take the teardown lock"
  log "teardown of $run (reason: $reason)"

  # --- instance(s): only ids discovered through the run tag are ever terminated
  local ids id st vols all_vols="" i
  aws_try ec2 describe-instances --filters "Name=tag:$GATE_TAG_RUN,Values=$run" \
    --query 'Reservations[].Instances[].InstanceId' --output text
  if (( TRY_RC != 0 )); then
    td_note instance "FAILED discovery: $TRY_ERR"; fails=$((fails + 1)); ids=""
  else
    ids=$TRY_OUT
  fi
  for id in $ids; do
    aws_try ec2 describe-instances --instance-ids "$id" --query 'Reservations[0].Instances[0].State.Name' --output text
    if (( TRY_RC != 0 )); then td_note "instance $id" "FAILED describe: $TRY_ERR"; fails=$((fails + 1)); continue; fi
    st=$TRY_OUT
    aws_try ec2 describe-instances --instance-ids "$id" --query 'Reservations[0].Instances[0].BlockDeviceMappings[].Ebs.VolumeId' --output text
    vols=$(tr -s '[:space:]' ',' <<<"$TRY_OUT" | sed 's/,$//')
    [[ -n $vols && $vols != None ]] && all_vols="$all_vols,$vols"
    if [[ $st != terminated ]]; then
      aws_try ec2 terminate-instances --instance-ids "$id" --query 'TerminatingInstances[0].CurrentState.Name' --output text
      if (( TRY_RC != 0 )); then td_note "instance $id" "FAILED terminate: $TRY_ERR"; fails=$((fails + 1)); continue; fi
      aws_try ec2 wait instance-terminated --instance-ids "$id"
      if (( TRY_RC != 0 )); then td_note "instance $id" "FAILED wait: $TRY_ERR"; fails=$((fails + 1)); continue; fi
    fi
    aws_try ec2 describe-instances --instance-ids "$id" --query 'Reservations[0].Instances[0].State.Name' --output text
    if [[ $TRY_RC == 0 && $TRY_OUT == terminated ]]; then
      td_note "instance $id" "VERIFIED terminated"
    else
      td_note "instance $id" "FAILED not terminated (state: ${TRY_OUT:-unknown})"; fails=$((fails + 1))
    fi
  done
  [[ -z $ids ]] && td_note instance "VERIFIED none found with tag $GATE_TAG_RUN=$run"

  # --- root/data volumes: DeleteOnTermination should have discarded them
  all_vols="$all_vols,$(state_get "$run" VOLUME_IDS)"
  local leftovers="" rows
  for i in 1 2 3 4 5 6 7 8 9 10 11 12; do
    aws_try ec2 describe-volumes --filters "Name=tag:$GATE_TAG_RUN,Values=$run" \
      --query "Volumes[?State!='deleted'].[VolumeId,State]" --output text
    if (( TRY_RC != 0 )); then leftovers="describe failed: $TRY_ERR"; break; fi
    rows=$TRY_OUT
    if [[ -z $rows ]]; then leftovers=""; break; fi
    leftovers=$rows
    # an owned, detached, tagged volume may be removed; anything else is only reported
    while read -r vid vst; do
      if [[ $vst == available ]]; then aws_try ec2 delete-volume --volume-id "$vid"; fi
    done <<<"$rows"
    sleep 10
  done
  if [[ -z $leftovers ]]; then
    td_note volumes "VERIFIED no tagged volume remains"
  else
    td_note volumes "FAILED remaining: $leftovers"; fails=$((fails + 1))
  fi
  local v
  for v in $(tr ',' ' ' <<<"$all_vols"); do
    [[ $v =~ ^vol-[0-9a-f]+$ ]] || continue
    aws_try ec2 describe-volumes --volume-ids "$v" --query 'Volumes[0].State' --output text
    if err_is_absent || [[ $TRY_OUT == deleted ]]; then td_note "volume $v" "VERIFIED gone"
    else td_note "volume $v" "FAILED still present: ${TRY_OUT:-$TRY_ERR}"; fails=$((fails + 1)); fi
  done

  # --- security group (retries only the dependency lag after instance termination)
  local sgs sg gone
  aws_try ec2 describe-security-groups --filters "Name=tag:$GATE_TAG_RUN,Values=$run" --query 'SecurityGroups[].GroupId' --output text
  if (( TRY_RC != 0 )); then td_note sg "FAILED discovery: $TRY_ERR"; fails=$((fails + 1)); sgs=""; else sgs=$TRY_OUT; fi
  for sg in $sgs; do
    gone=0
    for i in $(seq 1 20); do
      aws_try ec2 delete-security-group --group-id "$sg"
      if (( TRY_RC == 0 )); then gone=1; break; fi
      if [[ $TRY_ERR == *DependencyViolation* ]]; then sleep 15; continue; fi
      break
    done
    if (( gone == 1 )); then td_note "sg $sg" "VERIFIED deleted"; else td_note "sg $sg" "FAILED: $TRY_ERR"; fails=$((fails + 1)); fi
  done
  [[ -z $sgs ]] && td_note sg "VERIFIED none found with tag $GATE_TAG_RUN=$run"

  # --- IAM profile and role (names are derived from the run id; ownership is the run tag)
  local role profile arn arns
  role=$(role_name "$run"); profile=$(profile_name "$run")
  aws_try iam get-instance-profile --instance-profile-name "$profile" \
    --query "InstanceProfile.Tags[?Key=='$GATE_TAG_RUN'].Value | [0]" --output text
  if err_is_absent; then
    td_note "profile" "VERIFIED absent"
  elif (( TRY_RC != 0 )); then
    td_note "profile" "FAILED lookup: $TRY_ERR"; fails=$((fails + 1))
  elif [[ $TRY_OUT != "$run" ]]; then
    td_note "profile" "REFUSED: $profile exists without this run's tag; not touched"; fails=$((fails + 1))
  else
    aws_try iam remove-role-from-instance-profile --instance-profile-name "$profile" --role-name "$role"
    aws_try iam delete-instance-profile --instance-profile-name "$profile"
    if (( TRY_RC == 0 )); then td_note "profile" "VERIFIED deleted"; else td_note "profile" "FAILED: $TRY_ERR"; fails=$((fails + 1)); fi
  fi
  aws_try iam get-role --role-name "$role" --query "Role.Tags[?Key=='$GATE_TAG_RUN'].Value | [0]" --output text
  if err_is_absent; then
    td_note "role" "VERIFIED absent"
  elif (( TRY_RC != 0 )); then
    td_note "role" "FAILED lookup: $TRY_ERR"; fails=$((fails + 1))
  elif [[ $TRY_OUT != "$run" ]]; then
    td_note "role" "REFUSED: $role exists without this run's tag; not touched"; fails=$((fails + 1))
  else
    aws_try iam list-attached-role-policies --role-name "$role" --query 'AttachedPolicies[].PolicyArn' --output text
    arns=$TRY_OUT
    for arn in $arns; do
      if [[ $arn == "$GATE_SSM_POLICY_ARN" ]]; then
        aws_try iam detach-role-policy --role-name "$role" --policy-arn "$arn"
      else
        td_note "role" "REFUSED: unexpected attached policy $arn; role kept"; fails=$((fails + 1))
      fi
    done
    aws_try iam delete-role --role-name "$role"
    if (( TRY_RC == 0 )); then td_note "role" "VERIFIED deleted"; else td_note "role" "FAILED: $TRY_ERR"; fails=$((fails + 1)); fi
  fi

  # --- stop the CloudShell supervisor (never ourselves)
  local sup
  sup=$(state_get "$run" SUPERVISOR_PID)
  if [[ $sup =~ ^[0-9]+$ && $sup != "$$" ]] && tr '\0' ' ' <"/proc/$sup/cmdline" 2>/dev/null | grep -q "_supervise $run"; then
    kill "$sup" 2>/dev/null || true
    td_note supervisor "stopped pid $sup"
  fi

  if (( fails == 0 )); then
    state_set "$run" TEARDOWN complete
    echo "TEARDOWN VERIFIED: instance, volumes, security group, instance profile and role of $run are absent."
    return 0
  fi
  state_set "$run" TEARDOWN incomplete
  echo "TEARDOWN INCOMPLETE: $fails item(s) above need attention. Re-run: gate.sh teardown $run"
  return 1
}
