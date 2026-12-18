# shellcheck shell=bash
# Shared helpers for the T12 CloudShell platform gate. Sourced by gate.sh; no side effects on load.
# Platform gate only: see README.md for what a pass does and does not establish.

GATE_REGION='us-east-1'
GATE_INSTANCE_TYPE='m6i.xlarge'
GATE_TAG_RUN='entropia-gate-run'
GATE_TAG_OWNER_KEY='entropia-gate-owner'
GATE_TAG_OWNER_VAL='t12-msix-platform-gate'
GATE_AMI_NAME='Windows_Server-2022-English-Full-Base-*'
GATE_STATE_ROOT="${HOME}/.entropia-gate"
GATE_DEFAULT_MINUTES=100
GATE_MAX_MINUTES=115          # authorization is <= 2h; leaves margin for EC2 termination
GATE_SUPERVISOR_GRACE=300     # seconds the CloudShell supervisor waits after the guest deadline
GATE_SSM_POLICY_ARN='arn:aws:iam::aws:policy/AmazonSSMManagedInstanceCore'
GATE_CONFIRM_VALUE='launch-one-m6i.xlarge-us-east-1'
GATE_GUEST_ROOT='C:\ProgramData\entropia-gate'

log() { printf '%s %s\n' "$(date -u +%H:%M:%SZ)" "$*" >&2; }
die() { log "FATAL: $*"; exit 1; }
need() { command -v "$1" >/dev/null 2>&1 || die "required tool missing: $1"; }

# Every AWS call is pinned to the one authorized region. Credentials come from the
# CloudShell session only; nothing here reads, prints or exports them.
aws_() { aws --region "$GATE_REGION" --no-cli-pager "$@"; }

# Run an AWS call without aborting; sets TRY_RC, TRY_OUT, TRY_ERR.
aws_try() {
  local o e
  o=$(mktemp "${TMPDIR:-/tmp}/gate-o.XXXXXX") || return 1
  e=$(mktemp "${TMPDIR:-/tmp}/gate-e.XXXXXX") || return 1
  TRY_RC=0
  aws_ "$@" >"$o" 2>"$e" || TRY_RC=$?
  TRY_OUT=$(<"$o")
  TRY_ERR=$(<"$e")
  rm -f "$o" "$e"
  return 0
}
err_is_absent() {
  [[ $TRY_ERR == *NoSuchEntity* || $TRY_ERR == *NotFound* || $TRY_ERR == *"does not exist"* ]]
}

valid_run_id() { [[ ${1:-} =~ ^eg[0-9]{14}-[0-9a-f]{6}$ ]]; }
new_run_id() { printf 'eg%s-%s' "$(date -u +%Y%m%d%H%M%S)" "$(od -An -N3 -tx1 /dev/urandom | tr -d ' \n')"; }

state_dir() { printf '%s/%s' "$GATE_STATE_ROOT" "$1"; }

# State is plain KEY=value text, never sourced. Keys and values are validated so a
# value can never carry shell syntax.
state_set() {
  local run=$1 key=$2 val=$3 dir file tmp
  [[ $key =~ ^[A-Z0-9_]+$ ]] || die "bad state key: $key"
  [[ $val =~ ^[A-Za-z0-9_.:/@+=,-]*$ ]] || die "bad state value for $key"
  dir=$(state_dir "$run"); file="$dir/state.env"; tmp="$file.tmp.$$"
  (
    flock 8
    { if [[ -f $file ]]; then grep -v "^${key}=" "$file" || true; fi; printf '%s=%s\n' "$key" "$val"; } >"$tmp"
    mv -f "$tmp" "$file"
  ) 8>"$dir/state.lock"
}
state_get() {
  local file; file="$(state_dir "$1")/state.env"
  [[ -f $file ]] || return 0
  grep -m1 "^${2}=" "$file" | cut -d= -f2- || true
}

ec2_tags() { # run -> Tags=[...] fragment for --tag-specifications
  printf 'Tags=[{Key=%s,Value=%s},{Key=%s,Value=%s},{Key=Name,Value=entropia-gate-%s}]' \
    "$GATE_TAG_RUN" "$1" "$GATE_TAG_OWNER_KEY" "$GATE_TAG_OWNER_VAL" "$1"
}

role_name() { printf 'entropia-gate-%s-role' "$1"; }
profile_name() { printf 'entropia-gate-%s-profile' "$1"; }
sg_name() { printf 'entropia-gate-%s' "$1"; }
