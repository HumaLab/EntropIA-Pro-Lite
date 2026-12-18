#!/usr/bin/env bash
# T12 / S13 platform gate, CloudShell orchestrator. See README.md. Run it from AWS CloudShell only.
#
#   gate.sh preflight          read-only checks; no AWS mutation
#   gate.sh run                create the temporary resources, run the gate, ALWAYS tear down
#   gate.sh status [RUN_ID]    state, supervisor liveness, tail of the pipeline log
#   gate.sh teardown RUN_ID    verified removal of everything that run owns (idempotent)
#
# This is a platform lifecycle gate: it never claims app relay, config migration or Store delivery.
set -Eeuo pipefail
GATE_DIR=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# The reviewed runner: next to this script in the packed bundle, one level up in the repository.
GATE_RUNNER="$GATE_DIR/run-msix-lifecycle.ps1"
[[ -f $GATE_RUNNER ]] || GATE_RUNNER="$GATE_DIR/../run-msix-lifecycle.ps1"
# shellcheck source=lib.sh
. "$GATE_DIR/lib.sh"
# shellcheck source=aws-resources.sh
. "$GATE_DIR/aws-resources.sh"

usage() { sed -n '2,10p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'; }

# ---- read-only preflight -------------------------------------------------------------------

PF_VPC=""; PF_AMI=""; PF_SUBNET=""; PF_ROOT=""   # filled by do_preflight, stored by cmd_run

do_preflight() {
  local acct kind vpc ami name alias rootdev roottype created azs subnet sn_az line
  need aws; need python3; need sha256sum; need setsid; need flock
  aws_try sts get-caller-identity --query '[Account,Arn]' --output text
  (( TRY_RC == 0 )) || die "no usable AWS credentials in this shell: $TRY_ERR"
  acct=$(awk '{print $1}' <<<"$TRY_OUT"); kind=$(awk '{print $2}' <<<"$TRY_OUT" | cut -d: -f6 | cut -d/ -f1)
  log "caller: account ...${acct: -4}, principal type '$kind'; every call is pinned to $GATE_REGION (shell default: ${AWS_REGION:-unset})"

  aws_try ec2 describe-instances --filters "Name=tag-key,Values=$GATE_TAG_RUN" \
    "Name=instance-state-name,Values=pending,running,stopping,stopped,shutting-down" \
    --query 'Reservations[].Instances[].InstanceId' --output text
  (( TRY_RC == 0 )) || die "cannot list instances (ec2:DescribeInstances): $TRY_ERR"
  [[ -z $TRY_OUT ]] || die "gate instance(s) still alive ($TRY_OUT); run 'gate.sh teardown <RUN_ID>' first. One instance at a time."
  local d
  for d in "$GATE_STATE_ROOT"/eg*; do
    [[ -d $d ]] || continue
    [[ $(state_get "$(basename "$d")" TEARDOWN) == complete ]] || die "unfinished run $(basename "$d"): 'gate.sh teardown $(basename "$d")' first"
  done

  aws_try ec2 describe-vpcs --filters Name=isDefault,Values=true --query 'Vpcs[].VpcId' --output text
  (( TRY_RC == 0 )) || die "cannot list VPCs: $TRY_ERR"
  vpc=$TRY_OUT
  [[ $vpc =~ ^vpc-[0-9a-f]+$ ]] || die "expected exactly one default VPC, got: '$vpc'"

  aws_try ec2 describe-images --owners amazon \
    --filters "Name=name,Values=$GATE_AMI_NAME" Name=state,Values=available Name=platform,Values=windows Name=architecture,Values=x86_64 \
    --query 'sort_by(Images,&CreationDate)[-1].[ImageId,Name,ImageOwnerAlias,RootDeviceName,RootDeviceType,CreationDate]' --output text
  (( TRY_RC == 0 )) || die "cannot list AMIs: $TRY_ERR"
  read -r ami name alias rootdev roottype created <<<"$TRY_OUT"
  [[ $ami =~ ^ami-[0-9a-f]+$ && $name =~ ^Windows_Server-2022-English-Full-Base-[0-9.]+$ && $alias == amazon && $roottype == ebs ]] \
    || die "no official Amazon Windows_Server-2022-English-Full-Base AMI found (got: $TRY_OUT)"

  aws_try ec2 describe-instance-type-offerings --location-type availability-zone \
    --filters "Name=instance-type,Values=$GATE_INSTANCE_TYPE" --query 'InstanceTypeOfferings[].Location' --output text
  (( TRY_RC == 0 )) || die "cannot check $GATE_INSTANCE_TYPE offerings: $TRY_ERR"
  azs=$TRY_OUT
  aws_try ec2 describe-subnets --filters "Name=vpc-id,Values=$vpc" Name=default-for-az,Values=true Name=state,Values=available \
    --query 'Subnets[].[SubnetId,AvailabilityZone]' --output text
  (( TRY_RC == 0 )) || die "cannot list subnets: $TRY_ERR"
  subnet=""
  while read -r line; do
    sn_az=$(awk '{print $2}' <<<"$line")
    if [[ -z $subnet && $azs == *"$sn_az"* ]]; then subnet=$(awk '{print $1}' <<<"$line"); fi
  done <<<"$TRY_OUT"
  [[ $subnet =~ ^subnet-[0-9a-f]+$ ]] || die "no default subnet in an AZ that offers $GATE_INSTANCE_TYPE"

  # Dry runs authorize without creating anything. A refusal is final: no broader permission is sought.
  aws_try ec2 run-instances --dry-run --image-id "$ami" --instance-type "$GATE_INSTANCE_TYPE" --count 1 --subnet-id "$subnet" \
    --instance-initiated-shutdown-behavior terminate \
    --tag-specifications "ResourceType=instance,$(ec2_tags eg00000000000000-000000)"
  [[ $TRY_ERR == *DryRunOperation* ]] || die "ec2:RunInstances/CreateTags not permitted for this identity: ${TRY_ERR:-no DryRunOperation reply}"
  aws_try ec2 create-security-group --dry-run --group-name entropia-gate-dryrun --description dryrun --vpc-id "$vpc"
  [[ $TRY_ERR == *DryRunOperation* ]] || die "ec2:CreateSecurityGroup not permitted: ${TRY_ERR:-no DryRunOperation reply}"
  aws_try ssm describe-instance-information --max-items 1
  (( TRY_RC == 0 )) || die "ssm:DescribeInstanceInformation not permitted: $TRY_ERR"

  log "default VPC $vpc; AMI $ami ($name, owner alias $alias, created $created); subnet $subnet; $GATE_INSTANCE_TYPE offered there"
  log "NOT verifiable without mutation: iam:CreateRole/AttachRolePolicy/CreateInstanceProfile/AddRoleToInstanceProfile/PassRole, ssm:SendCommand. The first refusal stops the run and tears down; nothing is widened."
  PF_VPC=$vpc; PF_AMI=$ami; PF_SUBNET=$subnet; PF_ROOT=$rootdev
  echo "PREFLIGHT OK"
}

# ---- run: validate offline first, then preflight, then supervisor, then the detached pipeline ---

cmd_run() {
  [[ ${ENTROPIA_GATE_CONFIRM:-} == "$GATE_CONFIRM_VALUE" ]] \
    || die "refusing to create AWS resources: export ENTROPIA_GATE_CONFIRM=$GATE_CONFIRM_VALUE"
  local minutes=${ENTROPIA_GATE_MINUTES:-$GATE_DEFAULT_MINUTES}
  [[ $minutes =~ ^[0-9]+$ ]] && (( minutes >= 30 && minutes <= GATE_MAX_MINUTES )) \
    || die "ENTROPIA_GATE_MINUTES must be 30..$GATE_MAX_MINUTES (authorization: one instance for at most 2h)"
  local zip=${ENTROPIA_GATE_ZIP:-$HOME/entropia-msix-probe.zip} zsha=${ENTROPIA_GATE_ZIP_SHA256:-} chunk=${ENTROPIA_GATE_CHUNK_BYTES:-32768} sdk=${ENTROPIA_GATE_SDK_URL:-}
  [[ $zsha =~ ^[0-9a-f]{64}$ ]] || die "export ENTROPIA_GATE_ZIP_SHA256 with the lowercase sha256 you computed locally for the zip"
  [[ -f $zip ]] || die "fixture zip not found: $zip"
  [[ $chunk =~ ^[0-9]+$ ]] && (( chunk >= 4096 && chunk <= 57344 )) || die "ENTROPIA_GATE_CHUNK_BYTES must be 4096..57344"
  [[ -z $sdk || $sdk =~ ^https://[A-Za-z0-9./_?=\&%-]+$ ]] || die "ENTROPIA_GATE_SDK_URL must be a plain https URL"
  [[ -f $GATE_RUNNER ]] || die "run-msix-lifecycle.ps1 is not in the bundle (use pack-bundle.sh)"
  need python3; need sha256sum
  python3 -I "$GATE_DIR/gate_ssm.py" check-zip --zip "$zip" --sha256 "$zsha"

  do_preflight   # fails before any mutation
  local run dir now deadline
  run=$(new_run_id); dir=$(state_dir "$run")
  mkdir -p "$dir"; chmod 700 "$dir"
  state_set "$run" VPC_ID "$PF_VPC"; state_set "$run" AMI_ID "$PF_AMI"; state_set "$run" SUBNET_ID "$PF_SUBNET"; state_set "$run" ROOT_DEVICE "$PF_ROOT"
  now=$(date -u +%s); deadline=$((now + minutes * 60))
  state_set "$run" START_EPOCH "$now"; state_set "$run" DEADLINE_EPOCH "$deadline"; state_set "$run" MINUTES "$minutes"
  state_set "$run" ZIP_SHA256 "$zsha"
  export ENTROPIA_GATE_ZIP="$zip" ENTROPIA_GATE_ZIP_SHA256="$zsha" ENTROPIA_GATE_CHUNK_BYTES="$chunk" ENTROPIA_GATE_SDK_URL="$sdk"

  # The CloudShell supervisor exists BEFORE anything billable is created.
  setsid nohup "$GATE_DIR/gate.sh" _supervise "$run" >>"$dir/supervisor.log" 2>&1 </dev/null &
  local i sup=""
  for i in 1 2 3 4 5 6 7 8 9 10; do
    sup=$(state_get "$run" SUPERVISOR_PID)
    [[ $sup =~ ^[0-9]+$ ]] && kill -0 "$sup" 2>/dev/null && break
    sleep 1
  done
  [[ $sup =~ ^[0-9]+$ ]] && kill -0 "$sup" 2>/dev/null || die "supervisor did not start; nothing was created"
  setsid nohup "$GATE_DIR/gate.sh" _pipeline "$run" >>"$dir/pipeline.log" 2>&1 </dev/null &
  cat <<EOF
RUN $run started.
  hard deadline : $(date -u -d "@$deadline" +%FT%TZ) (guest self-shutdown -> EC2 terminate; supervisor +${GATE_SUPERVISOR_GRACE}s)
  follow        : tail -f $dir/pipeline.log
  status        : $GATE_DIR/gate.sh status $run
  evidence      : $dir/evidence-summary.txt (after the run)
  if the browser is lost, the guest still terminates itself at the deadline; then run
    $GATE_DIR/gate.sh teardown $run     (removes the SG, profile and role, and verifies)
EOF
}

# ---- detached supervisor: the CloudShell-side belt to the guest-side braces ---------------

cmd_supervise() {
  local run=$1 deadline
  valid_run_id "$run" || exit 2
  state_set "$run" SUPERVISOR_PID "$$"
  deadline=$(state_get "$run" DEADLINE_EPOCH)
  while (( $(date -u +%s) < deadline + GATE_SUPERVISOR_GRACE )); do
    [[ $(state_get "$run" TEARDOWN) == complete ]] && exit 0
    sleep 20
  done
  log "supervisor: deadline passed for $run; forcing teardown"
  teardown_run "$run" supervisor-deadline
}

# ---- detached pipeline ---------------------------------------------------------------------

PHASE=init; RUN=""; DIR=""; IID=""; CHUNK=32768

phase() { PHASE=$1; log "== phase: $1"; }

push_file() { # local remote [sha256]
  local sha=()
  [[ -n ${3:-} ]] && sha=(--sha256 "$3")
  python3 -I "$GATE_DIR/gate_ssm.py" push --instance-id "$IID" --local "$1" --remote "$2" --chunk-bytes "$CHUNK" "${sha[@]}"
}

# guest_step NAME MARKER SCRIPT [ARG...]: run a pushed guest script; every marker must appear.
guest_step() {
  local name=$1 marker=$2 script=$3 out rc=0
  shift 3
  out=$(python3 -I "$GATE_DIR/gate_ssm.py" run-guest --instance-id "$IID" --script "$script" -- "$@" 2>&1) || rc=$?
  printf '%s\n' "$out" | tee -a "$DIR/evidence.txt"
  (( rc == 0 )) || die "guest step '$name' failed (rc=$rc); see the output above"
  grep -qF -- "$marker" <<<"$out" || die "guest step '$name' did not report '$marker'"
}

pipeline_exit() {
  local rc=$1 trc
  trap - EXIT
  set +e
  if (( rc != 0 )); then
    log "PIPELINE FAILED in phase '$PHASE'"
    state_set "$RUN" GATE_RESULT "fail-$PHASE"
  else
    state_set "$RUN" GATE_RESULT pass
  fi
  teardown_run "$RUN" "pipeline-$PHASE"
  trc=$?
  echo "FINAL gate=$([[ $rc -eq 0 ]] && echo PASS || echo FAIL) teardown=$([[ $trc -eq 0 ]] && echo VERIFIED || echo INCOMPLETE) evidence=$DIR/evidence-summary.txt"
  [[ $rc -eq 0 && $trc -eq 0 ]]
  exit $?
}

cmd_pipeline() {
  RUN=$1
  valid_run_id "$RUN" || exit 2
  DIR=$(state_dir "$RUN")
  CHUNK=${ENTROPIA_GATE_CHUNK_BYTES:-32768}
  local zip=${ENTROPIA_GATE_ZIP:?} zsha=${ENTROPIA_GATE_ZIP_SHA256:?} sdk=${ENTROPIA_GATE_SDK_URL:-}
  local deadline runner_sha f guest="$GATE_GUEST_ROOT"
  deadline=$(state_get "$RUN" DEADLINE_EPOCH)
  runner_sha=$(sha256sum "$GATE_RUNNER" | cut -d' ' -f1)
  : >"$DIR/evidence.txt"; chmod 600 "$DIR/evidence.txt"
  trap 'pipeline_exit $?' EXIT

  phase launch
  create_iam "$RUN"
  create_sg "$RUN"
  launch_instance "$RUN"
  IID=$(state_get "$RUN" INSTANCE_ID)

  phase ssm-online
  python3 -I "$GATE_DIR/gate_ssm.py" wait-online --instance-id "$IID" --timeout 1500

  phase push-guest-scripts
  for f in gate-common.ps1 probe-context.ps1 user-entry.ps1 prepare-fixtures.ps1 run-gate.ps1; do
    echo "BUNDLE guest/$f sha256=$(sha256sum "$GATE_DIR/guest/$f" | cut -d' ' -f1)" | tee -a "$DIR/evidence.txt"
    push_file "$GATE_DIR/guest/$f" "$guest\\bin\\$f"
  done
  echo "BUNDLE run-msix-lifecycle.ps1 sha256=$runner_sha" | tee -a "$DIR/evidence.txt"
  push_file "$GATE_RUNNER" "$guest\\bin\\run-msix-lifecycle.ps1" "$runner_sha"
  if [[ -n $sdk ]]; then
    printf '%s\n' "$sdk" >"$DIR/sdk-url.txt"
    push_file "$DIR/sdk-url.txt" "$guest\\bin\\sdk-url.txt"
  fi

  phase probe
  guest_step probe 'PROBE-RESULT: PASS' probe-context.ps1 -DeadlineEpoch "$deadline"
  grep -qF 'DEADLINE-ARMED: yes' "$DIR/evidence.txt" || die "guest-side deadline was not confirmed"

  phase push-fixtures
  push_file "$zip" "$guest\\incoming\\fixtures.zip" "$zsha" | tee -a "$DIR/evidence.txt"

  phase prepare
  guest_step prepare 'PREPARE-RESULT: PASS' prepare-fixtures.ps1 -ZipSha256 "$zsha"

  phase lifecycle
  guest_step lifecycle 'GATE-RESULT: PASS' run-gate.ps1 -RunnerSha256 "$runner_sha"

  phase evidence
  grep -E '^(BUNDLE|PUSH-OK|\[ssm|GUEST|DEADLINE-ARMED|SYSTEM-CONTEXT|PROBE-RESULT|ARCHIVE|FIXTURE|CONNECTOR|RUNNER|SIGNTOOL|TEST-CERT|SIGNED|PREPARE-RESULT|EVIDENCE|GATE-RESULT)' \
    "$DIR/evidence.txt" >"$DIR/evidence-summary.txt" || true
  log "evidence summary: $DIR/evidence-summary.txt"
}

cmd_status() {
  local run=${1:-} dir
  if [[ -z $run ]]; then run=$(ls -1 "$GATE_STATE_ROOT" 2>/dev/null | grep -E '^eg[0-9]{14}-[0-9a-f]{6}$' | tail -n1 || true); fi
  valid_run_id "$run" || die "no run found (give a RUN_ID)"
  dir=$(state_dir "$run")
  echo "--- state ($dir/state.env) ---"; cat "$dir/state.env" 2>/dev/null || true
  local sup; sup=$(state_get "$run" SUPERVISOR_PID)
  if [[ $sup =~ ^[0-9]+$ ]] && kill -0 "$sup" 2>/dev/null; then echo "supervisor: alive (pid $sup)"; else echo "supervisor: not running"; fi
  echo "--- pipeline.log (tail) ---"; tail -n 25 "$dir/pipeline.log" 2>/dev/null || true
}

cmd_teardown() {
  local run=${1:-}
  valid_run_id "$run" || die "usage: gate.sh teardown <RUN_ID>"
  need aws; need flock
  teardown_run "$run" manual
}

main() {
  local cmd=${1:-help}
  shift || true
  case "$cmd" in
    preflight) do_preflight ;;
    run) cmd_run ;;
    status) cmd_status "$@" ;;
    teardown) cmd_teardown "$@" ;;
    _supervise) cmd_supervise "$@" ;;
    _pipeline) cmd_pipeline "$@" ;;
    help|-h|--help) usage ;;
    *) usage >&2; exit 2 ;;
  esac
}
main "$@"
