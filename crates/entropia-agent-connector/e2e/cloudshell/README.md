# CloudShell orchestration for the MSIX platform gate (T12 / S13, platform only)

Runs the existing `run-msix-lifecycle.ps1` fixtures on **one temporary EC2 Windows
guest** driven from AWS CloudShell, SSM only. **A pass proves exactly this:** an
unpackaged connector process kept its PID and start time, and kept answering
`ping`/`tools/list`, while two locally sideloaded same-family MSIX versions
(1.0.0.0 → 1.0.1.0) were deployed with `-ForceTargetApplicationShutdown`, as a
disposable standard Windows user, on Windows Server 2022. **It does not test**
the app relay, config migration, new pairings, a real Claude/OpenCode/Codex
client, the S11 scenarios, or Microsoft Store delivery, and it must not be cited
for any of them. Nothing in this bundle has been executed against AWS or a real
guest by its author; only the offline checks below ran.

## What the user authorized, and how the bundle stays inside it

| Authorization | Enforcement |
|---|---|
| one `m6i.xlarge`, `us-east-1`, ≤ 2 h | every call pinned to `us-east-1` (`lib.sh`); instance type constant; `ENTROPIA_GATE_MINUTES` 30..115; one instance at a time (preflight refuses while a tagged instance or an unfinished run exists); `--client-token` = run id, so retries cannot create a second instance |
| test certificate trust only inside the guest | generated in the guest, `-KeyExportPolicy NonExportable`, public part only in the guest's `LocalMachine\TrustedPeople` (never Root), 6 h validity; the private key is never read, exported or printed (SignTool uses it through the store) |
| one dedicated SSM-only role/profile | `entropia-gate-<RUN>-role` with only the AWS-managed `AmazonSSMManagedInstanceCore`, and `-profile`; both tagged with the run id; deleted only after the run tag is re-read |
| no inbound / public RDP / SSH | new security group with **zero** inbound rules (verified after creation); no key pair; IMDSv2 required; default outbound is kept because SSM and the Microsoft download need HTTPS out |
| no S3, public link, credential export | transfer is SSM `SendCommand` only; nothing reads or prints credentials; `check-bundle.sh` greps for these |
| reject missing permissions, do not broaden | the first `AccessDenied`/`Unauthorized` stops the step, tears down, and is printed; there is no fallback and no second identity |
| terminate / discard root volume | `--instance-initiated-shutdown-behavior terminate` + root `DeleteOnTermination=true`, both read back after launch |

## Files

| File | Role |
|---|---|
| `gate.sh` | entry point: `preflight`, `run`, `status`, `teardown` (plus internal `_supervise`, `_pipeline`) |
| `lib.sh` | constants, region pinning, tag/state helpers |
| `aws-resources.sh` | the only AWS-mutating code: IAM, security group, launch, **verified teardown** |
| `gate_ssm.py` | SSM-only transport: chunked, per-chunk and whole-file checksummed push; guest script runner; zip check; `selftest` |
| `guest/user-data.ps1` | guest hard deadline, armed at first boot before anything else |
| `guest/probe-context.ps1` | early probe: deadline armed? can a standard user get a non-elevated, non-SYSTEM, Appx-capable context? |
| `guest/prepare-fixtures.ps1` | validate fixture identity **then** SignTool, certificate, trust, signing |
| `guest/run-gate.ps1`, `guest/user-entry.ps1`, `guest/gate-common.ps1` | run the unchanged runner as the standard user; independent evidence check |
| `check-bundle.sh` | offline static checks (below); makes no AWS call |
| `pack-bundle.sh` | builds the upload tarball: this directory + the reviewed `run-msix-lifecycle.ps1`, LF line endings, `SHA256SUMS` |

## Execution steps

Local (Windows or any shell), nothing touches AWS:

1. `bash crates/entropia-agent-connector/e2e/cloudshell/check-bundle.sh`
2. `bash crates/entropia-agent-connector/e2e/cloudshell/pack-bundle.sh` → `entropia-gate-bundle.tar.gz` and its sha256.
3. Compute the sha256 of the fixture zip you uploaded (`Get-FileHash <your local zip>`); it must be 6032823 bytes.

CloudShell (us-east-1 console region recommended):

```bash
# upload entropia-gate-bundle.tar.gz via Actions > Upload file
sha256sum entropia-gate-bundle.tar.gz            # compare with step 2
tar -xzf entropia-gate-bundle.tar.gz && cd entropia-gate
sha256sum -c SHA256SUMS && bash check-bundle.sh   # prints its check count; no AWS call
ZIP_SHA=<64 lowercase hex from step 3>
sha256sum ~/entropia-msix-probe.zip               # must equal $ZIP_SHA
bash gate.sh preflight                            # read only; dry-runs; prints what it cannot pre-verify
export ENTROPIA_GATE_CONFIRM=launch-one-m6i.xlarge-us-east-1
export ENTROPIA_GATE_ZIP_SHA256=$ZIP_SHA
# only if the guest has no SignTool (Server 2022 AMI has no Windows SDK): official Microsoft https link
# copied from Microsoft's Windows SDK download page, not typed from memory:
export ENTROPIA_GATE_SDK_URL='https://...'
bash gate.sh run                                  # detaches; prints deadline and the follow/teardown commands
tail -f ~/.entropia-gate/<RUN>/pipeline.log
```

`run` validates everything offline first (confirmation value, deadline ≤ 115 min, zip hash,
zip contents, chunk size, URL shape), then the read-only AWS preflight, then starts the
CloudShell supervisor, and only then creates resources. The detached pipeline:

1. `launch`: role + profile, SG (zero inbound), instance (user data arms the guest deadline).
2. `ssm-online`: waits up to 25 min for the agent.
3. `push-guest-scripts`: the guest scripts, the reviewed runner and (only if set) the SDK URL file, each checksum-verified in the guest.
4. `probe`: **fails fast, before the large transfer**, if the deadline is not armed or the per-user context cannot be established.
5. `push-fixtures`: the zip, in 32 KiB checksummed chunks (≈185 `SendCommand` calls, expected 10–25 min).
6. `prepare`: archive hash → fixture identity → SignTool → test certificate → signing.
7. `lifecycle`: the unchanged runner as the standard user; positive evidence parsed and cross-checked with an independent `Get-AppxPackage -User`.
8. **always** `teardown_run`, whatever happened above, then `FINAL gate=… teardown=…`.

Result: `~/.entropia-gate/<RUN>/evidence-summary.txt` (script hashes, archive/fixture/connector/SignTool hashes,
certificate thumbprint, package full names, family, PID/start ticks, `GATE-RESULT`). Success means
`FINAL gate=PASS teardown=VERIFIED`. Anything else is a failure with the failing phase named.

## Deadline layers (all armed before or at instance creation)

1. **Guest, independent of SSM and CloudShell**: user data starts a `shutdown /t` timer and registers a SYSTEM scheduled task (`EntropiaGateDeadline`, `StartWhenAvailable`, survives a reboot). EC2 shutdown behavior is `terminate`, so the guest shutdown terminates the instance and discards the root volume. The probe step verifies the task exists at the expected time and aborts otherwise.
2. **CloudShell supervisor**: a detached `setsid nohup` process started *before* the first resource; at deadline + 5 min it runs the same verified teardown.
3. **Pipeline `EXIT` trap**: teardown on any failure, `die`, or normal end.

Browser loss: CloudShell may kill background processes after inactivity, so layer 2 is best effort. Layer 1 does not depend on it:
the instance terminates itself at the deadline (default 100 min after `run`, hard cap 115). What survives a lost
CloudShell is only the free IAM role/profile and the security group; remove them from a new CloudShell session with
`bash gate.sh teardown <RUN_ID>` (state lives in `~/.entropia-gate`; if it is gone, teardown rediscovers by the run
tag and the deterministic names). Teardown is idempotent and prints one line per resource, then
`TEARDOWN VERIFIED` or `TEARDOWN INCOMPLETE` (exit 1).

## Transfer design and its limits

Chosen: **SSM RunCommand with bounded, checksummed chunks** (needs only the AWS CLI and the managed policy above). Each
`SendCommand` carries one base64 chunk plus its SHA-256; the guest verifies it, writes it at an explicit offset (so a
retry is idempotent), and the last command verifies the whole file's size and SHA-256 and only then renames it from
`.part`. The local file hash must also equal the hash you supplied. Not chosen: `AWS-StartPortForwardingSession`
(works, faster, but needs `session-manager-plugin` installed in CloudShell and a listener started in the guest).

Unverified limit: the maximum `SendCommand` script size was not checked offline. The first chunk is the probe: a
size-type refusal on chunk 0 halves the chunk (down to 4 KiB) and restarts; `ENTROPIA_GATE_CHUNK_BYTES` sets the start.
A different refusal (throttling beyond 6 retries, `AccessDenied`) fails the run. SSM returns at most 24,000 characters of
output per step; the scripts print summaries and a 7,000-character log tail.

## Fixture identity, SignTool, trust

Before any certificate exists the guest checks the archive SHA-256, extracts only three entries by fixed names (no
`ExtractToDirectory`), and validates each unsigned package: entry allow-list, `Entropia.E2E.ConnectorLifecycle`,
publisher `CN=Entropia E2E Connector Lifecycle Test Only`, versions exactly `1.0.0.0`/`1.0.1.0`, x64, only the
`runFullTrust` capability, only `TargetDeviceFamily` as dependency (the guest has no other packages), no
`Extensions`/`AppExecutionAlias`, no signature, same connector bytes in both. The connector is then extracted from the
fixture and checked as PE x64. (Checked against real MakeAppx output for these fixtures in a local, uncommitted test.)

SignTool: an existing `Windows Kits\10\bin\<ver>\x64\signtool.exe` is used if present and must carry a valid Microsoft
Authenticode signature. The Server 2022 AMI has no SDK, so normally the official Windows SDK bootstrapper is downloaded
from the https URL you supply (final host must be `microsoft.com`, Authenticode valid, signer Microsoft Corporation) and
installed with `/features OptionId.SigningTools /quiet`. **That feature id and the URL are not verified offline** (I did
not invent a link). If it fails the run stops with a `SIGNTOOL-OBSTACLE:` line; nothing was signed or trusted.
Signed copies are re-validated (identity and connector bytes unchanged) and the PKCS#7 signer thumbprint must equal the
generated certificate.

## Per-user / UAC / Appx context (the part most likely to fail)

SSM runs as LocalSystem, which is not used for Appx and whose profile is not a user profile. The runner therefore runs as
`entgate`, a local **standard** user (never an administrator, so there is no UAC elevation to defeat), through a
scheduled task registered with a generated 32-character password (never printed, stored or put on a command line) at
`RunLevel Limited`, with the gate tree ACL-locked to SYSTEM/Administrators plus read for that user and write only to `out\`.
The probe asserts: token SID is that user, not SYSTEM, not in Administrators, Medium integrity, `USERPROFILE` under
`C:\Users\entgate`, an unpackaged process, `Get-AppxPackage` works, `AppXSvc` exists, sideloading is not disabled by
policy. Whether `Add-AppxPackage` succeeds in a password-logon (non-interactive) session is **not established until the
lifecycle step runs**; I could not confirm it from documentation offline. If it fails, the log tail and the exact Windows
error are printed and the gate fails; `0x80070569` means the user lacked the batch-logon right. Remaining obstacle in that
case: an interactive session (auto-logon + reboot, or RDP), which this bundle deliberately does not open.

## Offline checks (what has actually been run)

`check-bundle.sh` (no AWS call; a failing `aws` stub proves it): `bash -n` on every script; Python syntax and
`gate_ssm.py selftest` (68 checks: path/argument validation, chunk planning and reassembly with checksums, zip
validation); PowerShell parse of every guest script and the runner (user data rendered with sample values); forbidden
content (access keys, credential variables, S3, inbound rules or open CIDRs, profile switching, Root-store trust,
private-key access, dynamic evaluation); presence of the safety properties above; fixture validation precedes
certificate creation; only `aws-resources.sh` mutates; every refusal path (missing confirmation, > 2 h, missing or wrong
hash, bad chunk size/URL, bad run id) happens before any AWS call.

Not run (and therefore unproven): any AWS call, SSM transfer, SignTool, certificate/trust, scheduled-task user context,
`Add-AppxPackage`, the teardown against real resources, and `OptionId.SigningTools`.

## Cost and residue

One `m6i.xlarge` for ≤ 2 h plus the AMI's default-size gp3 root volume, a public IPv4 address for the same period, and a few hundred
SSM calls. After a verified teardown nothing the run created remains; the CloudShell state directory
`~/.entropia-gate/<RUN>` (no secrets) is left for evidence.
