#!/usr/bin/env python3
"""SSM-only transfer and command helper for the T12 CloudShell gate (standard library only).

Run as `python3 -I gate_ssm.py <command>`. Everything goes through `aws ssm` with the
CloudShell session's own credentials: no S3, no public link, no inbound port.

Commands:
  selftest                       offline checks, no AWS call
  check-zip --zip F [--sha256 H] offline validation of the uploaded fixture archive
  wait-online --instance-id I    wait until the SSM agent reports Online
  push --instance-id I --local F --remote C:\\ProgramData\\entropia-gate\\... [--sha256 H]
  run-guest --instance-id I --script NAME.ps1 [-- ARG ...]
"""
import argparse
import base64
import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
import time
import zipfile

REGION = 'us-east-1'
GUEST_ROOT = 'C:\\ProgramData\\entropia-gate'
GUEST_PATH_RE = re.compile(r'^C:\\ProgramData\\entropia-gate(\\[A-Za-z0-9_][A-Za-z0-9_.-]*)+$')
SCRIPT_NAME_RE = re.compile(r'^[A-Za-z0-9_][A-Za-z0-9_.-]*\.ps1$')
INSTANCE_RE = re.compile(r'^i-[0-9a-f]{8,17}$')
ARG_RE = re.compile(r'^[A-Za-z0-9_.:\\/=+-]+$')  # one token: no space, quote, ;, &, |, $, `, (, ), @ or comma
SHA_RE = re.compile(r'^[0-9a-f]{64}$')

DEFAULT_CHUNK = 32 * 1024
MIN_CHUNK = 4 * 1024
MAX_CHUNK = 56 * 1024
# Conservative ceiling for one SendCommand script. The real SSM limit was NOT verified offline:
# the first chunk doubles as the probe and halves itself on a size-type refusal.
MAX_SCRIPT_BYTES = 90_000
RUNNING = {'Pending', 'InProgress', 'Delayed', 'Cancelling'}
THROTTLE = ('ThrottlingException', 'Rate exceeded', 'TooManyRequestsException')
SIZE_HINT = re.compile(r'size|length|exceed|too (large|long|big)|limit|constraint', re.I)

# Fixture archive layout (selected by the same patterns in guest/prepare-fixtures.ps1).
V1_PATTERN = re.compile(r'(^|/)[^/]*1\.0\.0\.0[^/]*\.msix$')
V2_PATTERN = re.compile(r'(^|/)[^/]*1\.0\.1\.0[^/]*\.msix$')
RUNNER_PATTERN = re.compile(r'(^|/)run-msix-lifecycle\.ps1$')
MAX_MEMBER = 100 * 1024 * 1024


class GateError(Exception):
    pass


class SizeRefusal(GateError):
    pass


def sanitize(text):
    """Guest output is untrusted: drop control characters (terminal escapes) except newline/tab."""
    return ''.join(c for c in text if c in '\n\t' or ord(c) >= 32)


def aws(args, timeout=180):
    proc = subprocess.run(['aws', '--region', REGION, '--no-cli-pager', *args],
                          capture_output=True, text=True, timeout=timeout)
    return proc.returncode, proc.stdout, proc.stderr


def send_script(instance, script, exec_timeout):
    if not INSTANCE_RE.match(instance):
        raise GateError('bad instance id')
    params = {'commands': script.replace('\r\n', '\n').split('\n'), 'executionTimeout': [str(exec_timeout)]}
    with tempfile.TemporaryDirectory(prefix='gate-ssm-') as tmp:
        path = os.path.join(tmp, 'params.json')
        fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
        with os.fdopen(fd, 'w') as handle:
            json.dump(params, handle)
        for attempt in range(6):
            rc, out, err = aws(['ssm', 'send-command', '--document-name', 'AWS-RunPowerShellScript',
                                '--instance-ids', instance, '--parameters', 'file://' + path,
                                '--timeout-seconds', '120', '--comment', 'entropia-gate',
                                '--query', 'Command.CommandId', '--output', 'text'])
            if rc == 0:
                return out.strip()
            if any(t in err for t in THROTTLE):
                time.sleep(2 ** attempt)
                continue
            raise GateError('send-command refused: ' + err.strip())
        raise GateError('send-command throttled six times')


def wait_invocation(command_id, instance, limit):
    deadline = time.monotonic() + limit
    delay, missing = 1.0, 0
    while True:
        rc, out, err = aws(['ssm', 'get-command-invocation', '--command-id', command_id,
                            '--instance-id', instance, '--output', 'json'])
        if rc != 0:
            if 'InvocationDoesNotExist' in err and missing < 10:
                missing += 1
                time.sleep(2)
                continue
            if any(t in err for t in THROTTLE):
                time.sleep(3)
                continue
            raise GateError('get-command-invocation failed: ' + err.strip())
        inv = json.loads(out)
        if inv.get('Status') not in RUNNING:
            return inv
        if time.monotonic() > deadline:
            raise GateError('timed out waiting for command ' + command_id + ' (status ' + str(inv.get('Status')) + ')')
        time.sleep(delay)
        delay = min(delay * 1.5, 4.0)


def run_ps(instance, script, exec_timeout=600):
    command_id = send_script(instance, script, exec_timeout)
    return wait_invocation(command_id, instance, exec_timeout + 180)


# ---- chunked, checksummed transfer ---------------------------------------------------------

def ps_chunk(final_path, idx, offset, data):
    b64 = base64.b64encode(data).decode('ascii')
    sha = hashlib.sha256(data).hexdigest()
    mode = 'Create' if offset == 0 else 'OpenOrCreate'
    return (
        "$ErrorActionPreference = 'Stop'\n"
        f"$part = '{final_path}.part'\n"
        "New-Item -ItemType Directory -Force -Path (Split-Path -Parent $part) | Out-Null\n"
        f"$bytes = [Convert]::FromBase64String('{b64}')\n"
        "$sha = [BitConverter]::ToString([Security.Cryptography.SHA256]::Create().ComputeHash($bytes)).Replace('-', '').ToLowerInvariant()\n"
        f"if ($sha -ne '{sha}') {{ throw 'chunk {idx} checksum mismatch' }}\n"
        f"$fs = [IO.File]::Open($part, '{mode}', 'Write', 'None')\n"
        "try {\n"
        f"  if ($fs.Length -lt {offset}) {{ throw 'chunk {idx} would leave a gap' }}\n"
        f"  [void]$fs.Seek({offset}, 'Begin'); $fs.Write($bytes, 0, $bytes.Length); $fs.Flush($true)\n"
        "} finally { $fs.Dispose() }\n"
        f"Write-Output 'CHUNK-OK {idx} {sha}'\n"
    )


def ps_final(final_path, size, sha):
    return (
        "$ErrorActionPreference = 'Stop'\n"
        f"$part = '{final_path}.part'\n"
        f"$final = '{final_path}'\n"
        "$len = (Get-Item -LiteralPath $part).Length\n"
        f"if ($len -ne {size}) {{ throw \"size mismatch: $len\" }}\n"
        "$h = (Get-FileHash -Algorithm SHA256 -LiteralPath $part).Hash.ToLowerInvariant()\n"
        f"if ($h -ne '{sha}') {{ throw \"file checksum mismatch: $h\" }}\n"
        "Move-Item -Force -LiteralPath $part -Destination $final\n"
        "Write-Output \"FILE-OK $h $len\"\n"
    )


def file_digest(path):
    digest = hashlib.sha256()
    with open(path, 'rb') as handle:
        for block in iter(lambda: handle.read(1 << 20), b''):
            digest.update(block)
    return digest.hexdigest()


def plan_scripts(final_path, data, chunk):
    """Yield (idx, script) for each chunk; the last script also verifies and renames the file."""
    sha = hashlib.sha256(data).hexdigest()
    total = max(1, -(-len(data) // chunk))
    for idx in range(total):
        piece = data[idx * chunk:(idx + 1) * chunk]
        script = ps_chunk(final_path, idx, idx * chunk, piece)
        if idx == total - 1:
            script += ps_final(final_path, len(data), sha)
        yield idx, total, script


def _send_chunk(instance, idx, script, expect_marker, last_marker):
    if len(script.encode()) > MAX_SCRIPT_BYTES:
        raise SizeRefusal('chunk script exceeds the local ceiling; lower ENTROPIA_GATE_CHUNK_BYTES')
    last_err = ''
    for attempt in range(1, 4):
        try:
            inv = run_ps(instance, script, exec_timeout=300)
        except GateError as exc:
            last_err = str(exc)
            if idx == 0 and SIZE_HINT.search(last_err):
                raise SizeRefusal(last_err)
            time.sleep(2 * attempt)
            continue
        out = inv.get('StandardOutputContent', '')
        if inv.get('Status') == 'Success' and expect_marker in out and (last_marker is None or last_marker in out):
            return
        last_err = f"status={inv.get('Status')} detail={inv.get('StatusDetails')} stderr={sanitize(inv.get('StandardErrorContent', ''))[:400]}"
        if idx == 0 and SIZE_HINT.search(last_err):
            raise SizeRefusal(last_err)
        time.sleep(2 * attempt)
    raise GateError(f'chunk {idx} failed after 3 attempts: {last_err}')


def push(instance, local, remote, chunk, expect_sha):
    if not GUEST_PATH_RE.match(remote):
        raise GateError('remote path must be C:\\ProgramData\\entropia-gate\\<name>[\\<name>...] with plain characters')
    if not MIN_CHUNK <= chunk <= MAX_CHUNK:
        raise GateError(f'chunk size must be {MIN_CHUNK}..{MAX_CHUNK}')
    size = os.path.getsize(local)
    if size == 0:
        raise GateError('refusing to push an empty file')
    digest = file_digest(local)
    if expect_sha and expect_sha != digest:
        raise GateError(f'local file sha256 {digest} differs from the expected value')
    with open(local, 'rb') as handle:
        data = handle.read()
    started = time.monotonic()
    while True:
        try:
            for idx, total, script in plan_scripts(remote, data, chunk):
                last = idx == total - 1
                _send_chunk(instance, idx, script, f"CHUNK-OK {idx} ", f"FILE-OK {digest} {size}" if last else None)
                if total > 1 and (idx % 10 == 0 or last):
                    done = (idx + 1) / total
                    elapsed = time.monotonic() - started
                    print(f'  chunk {idx + 1}/{total} ({done:.0%}) elapsed {elapsed:.0f}s eta {elapsed / done - elapsed:.0f}s', flush=True)
            break
        except SizeRefusal as exc:
            if chunk // 2 < MIN_CHUNK:
                raise GateError(f'SSM refused even {chunk} byte chunks: {exc}')
            chunk //= 2
            print(f'  size-type refusal on chunk 0 ({sanitize(str(exc))[:200]}); retrying with {chunk} byte chunks', flush=True)
    total = max(1, -(-size // chunk))
    print(f'PUSH-OK {remote} sha256={digest} bytes={size} chunks={total} chunk_bytes={chunk} seconds={time.monotonic() - started:.0f}')


# ---- commands ------------------------------------------------------------------------------

def run_guest(instance, script_name, args):
    if not SCRIPT_NAME_RE.match(script_name):
        raise GateError('bad script name')
    for token in args:
        if not ARG_RE.match(token):
            raise GateError(f'argument token not allowed: {token!r}')
    path = f'{GUEST_ROOT}\\bin\\{script_name}'
    ps = 'C:\\Windows\\System32\\WindowsPowerShell\\v1.0\\powershell.exe'
    script = (f"& '{ps}' -NoProfile -NonInteractive -ExecutionPolicy Bypass -File '{path}' {' '.join(args)}\n"
              "exit $LASTEXITCODE\n")
    inv = run_ps(instance, script, exec_timeout=3000)
    print(f"[ssm status={inv.get('Status')} detail={inv.get('StatusDetails')} rc={inv.get('ResponseCode')}]")
    stdout = sanitize(inv.get('StandardOutputContent', ''))
    stderr = sanitize(inv.get('StandardErrorContent', ''))
    if stdout:
        print(stdout.rstrip())
    if stderr.strip():
        print('--- stderr ---')
        print(stderr.rstrip())
    return inv.get('Status') == 'Success'


def wait_online(instance, timeout):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        rc, out, err = aws(['ssm', 'describe-instance-information', '--filters', f'Key=InstanceIds,Values={instance}',
                            '--query', 'InstanceInformationList[0].[PingStatus,PlatformType]', '--output', 'text'])
        if rc != 0 and 'AccessDenied' in err:
            raise GateError('ssm:DescribeInstanceInformation denied: ' + err.strip())
        words = out.split()
        if rc == 0 and words[:2] == ['Online', 'Windows']:
            print(f'SSM-ONLINE {instance}')
            return
        time.sleep(15)
    raise GateError(f'{instance} did not report Online to SSM within {timeout}s (instance profile, agent or outbound HTTPS)')


def check_zip(path, expect_sha):
    digest = file_digest(path)
    if expect_sha and digest != expect_sha:
        raise GateError(f'zip sha256 {digest} differs from the expected {expect_sha}')
    with zipfile.ZipFile(path) as archive:
        bad = archive.testzip()
        if bad:
            raise GateError(f'corrupt zip member: {bad}')
        total = 0
        for info in archive.infolist():
            name = info.filename
            if name.startswith(('/', '\\')) or '..' in name.split('/') or '\\' in name or re.match(r'^[A-Za-z]:', name):
                raise GateError(f'unsafe zip entry name: {name!r}')
            if info.file_size > MAX_MEMBER:
                raise GateError(f'zip entry too large: {name}')
            total += info.file_size
        if total > 4 * MAX_MEMBER:
            raise GateError('zip expands beyond the size ceiling')
        names = [i.filename for i in archive.infolist() if not i.is_dir()]
        picked = {}
        for label, pattern in (('v1.0.0.0 msix', V1_PATTERN), ('v1.0.1.0 msix', V2_PATTERN), ('run-msix-lifecycle.ps1', RUNNER_PATTERN)):
            found = [n for n in names if pattern.search(n)]
            if len(found) != 1:
                raise GateError(f'expected exactly one {label} in the zip, found {len(found)}')
            picked[label] = found[0]
    print(f'ZIP-OK sha256={digest} bytes={os.path.getsize(path)} entries={len(names)} ' + ' '.join(f'{k.split()[0]}={v}' for k, v in picked.items()))


def selftest():
    import io
    import random
    checks = 0

    def ok(cond, label):
        nonlocal checks
        if not cond:
            raise SystemExit(f'selftest FAILED: {label}')
        checks += 1

    for good in ('C:\\ProgramData\\entropia-gate\\bin\\a.ps1', 'C:\\ProgramData\\entropia-gate\\incoming\\fixtures.zip'):
        ok(GUEST_PATH_RE.match(good), good)
    for bad in ('C:\\Windows\\x', 'C:\\ProgramData\\entropia-gate\\..\\x', "C:\\ProgramData\\entropia-gate\\a'b",
                'C:\\ProgramData\\entropia-gate\\a b', 'C:\\ProgramData\\entropia-gate', 'D:\\ProgramData\\entropia-gate\\x'):
        ok(not GUEST_PATH_RE.match(bad), bad)
    for bad in ('a;b', 'a b', '$(x)', "a'b", 'a`b', 'a|b', 'a&b', 'a,b', '@x'):
        ok(not ARG_RE.match(bad), bad)
    ok(ARG_RE.match('-DeadlineEpoch') and ARG_RE.match('1766000000') and ARG_RE.match('C:\\x\\y.zip'), 'good args')
    ok(sanitize('a\x1b[31mb\n') == 'a[31mb\n', 'sanitize strips ESC')

    random.seed(7)
    payload = bytes(random.getrandbits(8) for _ in range(150_001))
    remote = 'C:\\ProgramData\\entropia-gate\\incoming\\x.bin'
    rebuilt = bytearray()
    scripts = list(plan_scripts(remote, payload, 16 * 1024))
    ok(len(scripts) == 10, 'chunk count')
    for idx, total, script in scripts:
        b64 = re.search(r"FromBase64String\('([^']+)'\)", script).group(1)
        piece = base64.b64decode(b64)
        sha = re.search(r"-ne '([0-9a-f]{64})'\) \{ throw 'chunk", script).group(1)
        ok(hashlib.sha256(piece).hexdigest() == sha, f'chunk {idx} sha')
        ok(len(script.encode()) < MAX_SCRIPT_BYTES, f'chunk {idx} size')
        ok(('FILE-OK' in script) == (idx == total - 1), f'final only on last chunk {idx}')
        ok(("'Create'" in script) == (idx == 0), f'truncate only on chunk 0 {idx}')
        rebuilt += piece
    ok(bytes(rebuilt) == payload, 'reassembly')
    ok(hashlib.sha256(payload).hexdigest() in scripts[-1][2] and f'-ne {len(payload)}' in scripts[-1][2], 'final checks digest and size')
    single = list(plan_scripts(remote, b'abc', 16 * 1024))
    ok(len(single) == 1 and 'FILE-OK' in single[0][2] and 'CHUNK-OK 0' in single[0][2], 'single chunk is verified in one command')
    big = max(len(s.encode()) for _, _, s in plan_scripts(remote, payload, MAX_CHUNK))
    ok(big < MAX_SCRIPT_BYTES, f'largest allowed chunk fits the local ceiling ({big})')

    def build(members):
        buf = io.BytesIO()
        with zipfile.ZipFile(buf, 'w') as archive:
            for name, body in members.items():
                archive.writestr(name, body)
        return buf.getvalue()

    with tempfile.TemporaryDirectory(prefix='gate-selftest-') as tmp:
        good = os.path.join(tmp, 'good.zip')
        with open(good, 'wb') as handle:
            handle.write(build({'x/connector-lifecycle-1.0.0.0.msix': b'a', 'x/connector-lifecycle-1.0.1.0.msix': b'b',
                                'run-msix-lifecycle.ps1': b'c'}))
        check_zip(good, file_digest(good))
        for label, members in (
            ('traversal', {'../x.msix': b'a'}),
            ('missing v2', {'a-1.0.0.0.msix': b'a', 'run-msix-lifecycle.ps1': b'c'}),
            ('duplicate runner', {'a-1.0.0.0.msix': b'a', 'a-1.0.1.0.msix': b'b', 'run-msix-lifecycle.ps1': b'c', 'd/run-msix-lifecycle.ps1': b'c'}),
        ):
            path = os.path.join(tmp, 'bad.zip')
            with open(path, 'wb') as handle:
                handle.write(build(members))
            try:
                check_zip(path, None)
            except GateError:
                checks += 1
            else:
                raise SystemExit(f'selftest FAILED: zip {label} accepted')
        try:
            check_zip(good, '0' * 64)
        except GateError:
            checks += 1
        else:
            raise SystemExit('selftest FAILED: wrong zip sha accepted')
    print(f'selftest OK ({checks} checks)')


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest='cmd', required=True)
    sub.add_parser('selftest')
    p = sub.add_parser('check-zip')
    p.add_argument('--zip', required=True)
    p.add_argument('--sha256')
    p = sub.add_parser('wait-online')
    p.add_argument('--instance-id', required=True)
    p.add_argument('--timeout', type=int, default=1500)
    p = sub.add_parser('push')
    p.add_argument('--instance-id', required=True)
    p.add_argument('--local', required=True)
    p.add_argument('--remote', required=True)
    p.add_argument('--sha256')
    p.add_argument('--chunk-bytes', type=int, default=int(os.environ.get('ENTROPIA_GATE_CHUNK_BYTES', DEFAULT_CHUNK)))
    p = sub.add_parser('run-guest')
    p.add_argument('--instance-id', required=True)
    p.add_argument('--script', required=True)
    p.add_argument('args', nargs=argparse.REMAINDER)
    ns = parser.parse_args()
    try:
        if ns.cmd == 'selftest':
            selftest()
        elif ns.cmd == 'check-zip':
            if ns.sha256 and not SHA_RE.match(ns.sha256):
                raise GateError('--sha256 must be 64 lowercase hex characters')
            check_zip(ns.zip, ns.sha256)
        elif ns.cmd == 'wait-online':
            wait_online(ns.instance_id, ns.timeout)
        elif ns.cmd == 'push':
            if ns.sha256 and not SHA_RE.match(ns.sha256):
                raise GateError('--sha256 must be 64 lowercase hex characters')
            push(ns.instance_id, ns.local, ns.remote, ns.chunk_bytes, ns.sha256)
        elif ns.cmd == 'run-guest':
            extra = ns.args[1:] if ns.args[:1] == ['--'] else ns.args
            sys.exit(0 if run_guest(ns.instance_id, ns.script, extra) else 1)
    except GateError as exc:
        print(f'gate_ssm: {sanitize(str(exc))}', file=sys.stderr)
        sys.exit(1)


if __name__ == '__main__':
    main()
