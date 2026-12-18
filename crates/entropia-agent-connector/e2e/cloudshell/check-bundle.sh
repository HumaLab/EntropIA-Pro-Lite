#!/usr/bin/env bash
# Offline sanity checks for the CloudShell bundle. Makes NO AWS call: a stub `aws` that fails loudly
# and records any invocation is placed first on PATH, and the run must never touch it.
#   bash check-bundle.sh
set -Eeuo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
runner="$here/../run-msix-lifecycle.ps1"
[[ -f $runner ]] || runner="$here/run-msix-lifecycle.ps1"
checks=0
fail() { echo "check-bundle: FAIL: $*" >&2; exit 1; }
ok() { checks=$((checks + 1)); }

PY=""
for candidate in python3 python; do
  if "$candidate" -I -c 'import sys; sys.exit(0 if sys.version_info >= (3, 8) else 1)' >/dev/null 2>&1; then PY=$candidate; break; fi
done
[[ -n $PY ]] || fail "no usable Python 3.8+"

scratch=$(mktemp -d "${TMPDIR:-/tmp}/gate-check.XXXXXX")
trap 'rm -rf "$scratch"' EXIT
mkdir "$scratch/stub"
printf '#!/bin/sh\necho "aws $*" >> "%s/aws-calls.log"\nexit 97\n' "$scratch" >"$scratch/stub/aws"
printf '#!/bin/sh\nexec %s "$@"\n' "$(command -v "$PY")" >"$scratch/stub/python3"
chmod +x "$scratch/stub/aws" "$scratch/stub/python3"
export PATH="$scratch/stub:$PATH"
export HOME="$scratch/home"; mkdir -p "$HOME"

# 1. shell syntax
for f in "$here"/*.sh; do bash -n "$f" || fail "bash -n $f"; ok; done

# 2. python syntax + offline self test (no bytecode written into the tree)
PYTHONDONTWRITEBYTECODE=1 "$PY" -I -c 'import ast,sys; ast.parse(open(sys.argv[1], encoding="utf-8").read())' "$here/gate_ssm.py" || fail "gate_ssm.py syntax"; ok
PYTHONDONTWRITEBYTECODE=1 "$PY" -I "$here/gate_ssm.py" selftest >/dev/null || fail "gate_ssm.py selftest"; ok

# 3. PowerShell syntax (Windows PowerShell 5.1 or pwsh when available; user data minus its wrapper tags)
ps=""
for candidate in powershell.exe pwsh powershell; do command -v "$candidate" >/dev/null 2>&1 && { ps=$candidate; break; }; done
if [[ -n $ps ]]; then
  mkdir "$scratch/ps"
  grep -v -E '^</?powershell>$' "$here/guest/user-data.ps1" \
    | sed -e 's/@DEADLINE_EPOCH@/1766000000/g' -e 's/@RUN_ID@/eg20261217000000-abcdef/g' >"$scratch/ps/user-data.body.ps1"
  cat >"$scratch/ps/parse.ps1" <<'PS'
param([Parameter(ValueFromRemainingArguments = $true)][string[]]$Files)
$bad = 0
foreach ($f in $Files) {
  $tokens = $null; $errors = $null
  [System.Management.Automation.Language.Parser]::ParseFile($f, [ref]$tokens, [ref]$errors) | Out-Null
  if ($errors.Count) { $errors | ForEach-Object { Write-Output "$f : $_" }; $bad++ }
}
exit $bad
PS
  winpath() { if command -v cygpath >/dev/null 2>&1; then cygpath -w "$1"; else printf '%s' "$1"; fi; }
  files=()
  for f in "$here"/guest/*.ps1 "$runner" "$scratch/ps/user-data.body.ps1"; do
    [[ $f == */guest/user-data.ps1 ]] && continue   # template with placeholders: parsed rendered, below
    files+=("$(winpath "$f")")
  done
  "$ps" -NoProfile -ExecutionPolicy Bypass -File "$(winpath "$scratch/ps/parse.ps1")" "${files[@]}" || fail "PowerShell parse errors"; ok
else
  echo "check-bundle: note: no PowerShell available, guest scripts were NOT parsed" >&2
fi

# 4. forbidden content (everywhere except this file)
scan() { # label regex
  if grep -rnE --exclude=check-bundle.sh --exclude-dir=__pycache__ -e "$2" "$here"; then fail "forbidden: $1"; fi; ok
}
scan 'literal AWS access key'   'A[SK]IA[0-9A-Z]{16}'
scan 'credential variable'      'aws_secret_access_key|aws_session_token|AWS_SECRET_ACCESS_KEY|AWS_SESSION_TOKEN|AWS_ACCESS_KEY_ID'
scan 'S3 transfer'              's3://|aws s3|s3api'
scan 'inbound rule or open CIDR' 'authorize-security-group|0\.0\.0\.0/0|::/0'
scan 'AWS profile switching'    'aws[_a-z]* [^#]*--profile|AWS_PROFILE|AWS_DEFAULT_PROFILE'
scan 'Root store trust'         'LocalMachine\\Root|CurrentUser\\Root'
scan 'private key access'       'Export-PfxCertificate|\.PrivateKey|GetRSAPrivateKey|ExportPrivateKey|ExportParameters'
scan 'dynamic evaluation'       'Invoke-Expression|(^|[;[:space:]])iex[[:space:]]'
scan 'unsigned-install shortcut' 'AllowUnsigned'

# 5. required safety properties are present
need_text() { grep -qF -- "$2" "$here/$1" || fail "$1 lacks: $2"; ok; }
need_text lib.sh "GATE_REGION='us-east-1'"
need_text lib.sh "GATE_INSTANCE_TYPE='m6i.xlarge'"
need_text aws-resources.sh '--instance-initiated-shutdown-behavior terminate'
need_text aws-resources.sh 'HttpTokens=required'
need_text aws-resources.sh 'DeleteOnTermination=true'
need_text aws-resources.sh '--client-token'
need_text aws-resources.sh 'ec2 wait instance-terminated'
need_text gate.sh 'setsid nohup "$GATE_DIR/gate.sh" _supervise'
need_text guest/user-data.ps1 'shutdown.exe'
need_text guest/user-data.ps1 'EntropiaGateDeadline'
need_text guest/user-data.ps1 '-StartWhenAvailable'
need_text guest/user-data.ps1 'AutoLogonCount -Value 1'
need_text guest/user-data.ps1 '-Encoding Unicode'
need_text guest/gate-common.ps1 '-RunLevel Limited'
need_text guest/gate-common.ps1 '-LogonType Interactive'
need_text guest/gate-common.ps1 'Remove-ItemProperty -Path $winlogon -Name DefaultPassword'
need_text guest/probe-context.ps1 'shutdown.exe'
need_text guest/prepare-fixtures.ps1 '-KeyExportPolicy NonExportable'
need_text guest/prepare-fixtures.ps1 'Cert:\LocalMachine\TrustedPeople'
need_text guest/prepare-fixtures.ps1 'Get-AuthenticodeSignature'
# identity validation must come before the certificate is created or trusted
validate_line=$(grep -n "Assert-FixturePackage (Join-Path \$work 'v1.unsigned.msix')" "$here/guest/prepare-fixtures.ps1" | head -n1 | cut -d: -f1)
cert_line=$(grep -n '^\$cert = New-SelfSignedCertificate' "$here/guest/prepare-fixtures.ps1" | head -n1 | cut -d: -f1)
[[ -n $validate_line && -n $cert_line && $validate_line -lt $cert_line ]] || fail "fixture validation must precede certificate creation"; ok
# the guest-side hard deadline must be rendered into user data at launch
need_text aws-resources.sh 'guest/user-data.ps1'

# 6. only aws-resources.sh (and the SSM helper) may mutate; preflight mutations must be dry runs
if grep -nE '(aws_|aws_try)[^#]*(create-|delete-|terminate-|run-instances|attach-|detach-|add-role|remove-role|send-command)' "$here/gate.sh" "$here/lib.sh" | grep -v -- '--dry-run'; then
  fail "mutating AWS call outside aws-resources.sh"
fi; ok

# 7. behavior with a failing aws stub: every refusal must happen before any AWS call
expect_refusal() { # label expected-text -- command...
  local label=$1 text=$2; shift 3
  local out rc=0
  out=$("$@" 2>&1) || rc=$?
  [[ $rc -ne 0 ]] || fail "$label: expected a refusal, got exit 0"
  [[ $out == *"$text"* ]] || fail "$label: expected '$text' in: $out"
  ok
}
gate="$here/gate.sh"
confirm='launch-one-m6i.xlarge-us-east-1'
expect_refusal 'no confirmation'  'refusing to create AWS resources' -- env -u ENTROPIA_GATE_CONFIRM bash "$gate" run
expect_refusal 'wrong confirmation' 'refusing to create AWS resources' -- env ENTROPIA_GATE_CONFIRM=yes bash "$gate" run
expect_refusal 'deadline > 2h'    'ENTROPIA_GATE_MINUTES' -- env ENTROPIA_GATE_CONFIRM=$confirm ENTROPIA_GATE_MINUTES=121 bash "$gate" run
expect_refusal 'no zip hash'      'ENTROPIA_GATE_ZIP_SHA256' -- env -u ENTROPIA_GATE_ZIP_SHA256 ENTROPIA_GATE_CONFIRM=$confirm bash "$gate" run
expect_refusal 'bad chunk size'   'ENTROPIA_GATE_CHUNK_BYTES' -- env ENTROPIA_GATE_CONFIRM=$confirm ENTROPIA_GATE_ZIP_SHA256="$(printf 'a%.0s' $(seq 64))" ENTROPIA_GATE_ZIP="$here/gate.sh" ENTROPIA_GATE_CHUNK_BYTES=10 bash "$gate" run
expect_refusal 'bad SDK URL'      'plain https URL' -- env ENTROPIA_GATE_CONFIRM=$confirm ENTROPIA_GATE_ZIP_SHA256="$(printf 'a%.0s' $(seq 64))" ENTROPIA_GATE_ZIP="$here/gate.sh" ENTROPIA_GATE_SDK_URL='http://example.invalid/x' bash "$gate" run
expect_refusal 'invalid run id'   'usage: gate.sh teardown' -- bash "$gate" teardown ../../etc
expect_refusal 'unknown command'  'gate.sh preflight' -- bash "$gate" nonsense

# fixture zip with the wrong hash is refused offline, a valid one passes the offline check
"$PY" -I - "$scratch/fixtures.zip" <<'PY'
import sys, zipfile
with zipfile.ZipFile(sys.argv[1], 'w') as z:
    z.writestr('p/connector-lifecycle-1.0.0.0.msix', b'1'); z.writestr('p/connector-lifecycle-1.0.1.0.msix', b'2'); z.writestr('run-msix-lifecycle.ps1', b'3')
PY
expect_refusal 'zip hash mismatch' 'differs from the expected' -- env ENTROPIA_GATE_CONFIRM=$confirm ENTROPIA_GATE_ZIP_SHA256="$(printf 'a%.0s' $(seq 64))" ENTROPIA_GATE_ZIP="$scratch/fixtures.zip" bash "$gate" run
bash "$gate" help >/dev/null || fail "help"; ok
[[ ! -e "$scratch/aws-calls.log" ]] || fail "an AWS call was attempted offline: $(cat "$scratch/aws-calls.log")"; ok

echo "check-bundle: OK ($checks checks, no AWS call made)"
