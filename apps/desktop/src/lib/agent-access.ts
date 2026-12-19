import { invoke } from '@tauri-apps/api/core'
import { agentSetupCopy } from './i18n'

/**
 * Frontend client of the agent endpoint's settings surface (D11).
 *
 * Every wrapper is a thin `invoke`: the backend owns pairing, tokens and the
 * endpoint itself. No value that crosses this boundary ever contains a token —
 * the client view has fields for id, name, scopes and timestamps only (S4).
 */

/**
 * What a paired client may do. Every pairing gets `read`; the owner can add
 * `local_write`, `remote_spend` and `web` (see {@link AgentGrants}).
 */
export type AgentScope =
  'read' | 'local_write' | 'remote_spend' | 'external_write' | 'admin' | 'web'

/**
 * Where the client's token is stored (D14): the OS credential store, or the
 * owner-only file the app falls back to on a machine without one. Non-secret, so
 * the panel can say which it is.
 */
export type AgentTokenStore = 'keyring' | 'file'

/** One paired assistant, as the panel lists it. */
export interface AgentClient {
  id: string
  name: string
  scopes: AgentScope[]
  /** The keyring, or the protected file when this machine has no keyring. */
  tokenStore: AgentTokenStore
  /** Unix seconds. */
  createdAt: number
  /** Unix seconds; `null` while the client never connected. */
  lastUsedAt: number | null
}

export interface AgentAccessStatus {
  /** Active dev profile; null for the shared/release archive. */
  profile: string | null
  /** The persisted switch. */
  enabled: boolean
  /** Whether the loopback endpoint is listening right now. */
  running: boolean
  /** The ephemeral port while it listens. */
  port: number | null
  clients: AgentClient[]
  /** Folders assistants may import from, as real paths. */
  importFolders: string[]
  /** Enabled folders whose subfolders assistants may also import from. */
  importFoldersRecursive: string[]
}

/** File counts reported for an enabled import folder. */
export interface ImportFolderScan {
  path: string
  recursive: boolean
  files: number
  nestedOutside: number
  truncated: boolean
}

export interface CreatedAgentClient {
  client: AgentClient
  status: AgentAccessStatus
}

/**
 * The scopes the owner can grant from this panel. `read` comes with every
 * pairing and the remaining scopes (`external_write`, `admin`) are not offered.
 */
export interface AgentGrants {
  /** Prepare, pause, cancel and reprioritize processing batches. */
  localWrite: boolean
  /** Ask to start paid processing; each request is still approved in the app. */
  remoteSpend: boolean
  /** Ask to open a page in the Navegador; each page is still approved in the app. */
  web: boolean
}

/** The grants a client currently holds. */
export function grantsOf(client: AgentClient): AgentGrants {
  return {
    localWrite: client.scopes.includes('local_write'),
    remoteSpend: client.scopes.includes('remote_spend'),
    web: client.scopes.includes('web'),
  }
}

/** Let assistants import from a folder; answers with the fresh status. */
export function agentImportFolderAdd(path: string): Promise<AgentAccessStatus> {
  return invoke<AgentAccessStatus>('agent_import_folder_add', { path })
}

/** Stop assistant imports from a folder; answers with the fresh status. */
export function agentImportFolderRemove(path: string): Promise<AgentAccessStatus> {
  return invoke<AgentAccessStatus>('agent_import_folder_remove', { path })
}

/** Set whether imports from one folder include its subfolders. */
export function setImportFolderRecursive(
  path: string,
  recursive: boolean
): Promise<AgentAccessStatus> {
  return invoke<AgentAccessStatus>('agent_import_folder_set_recursive', { path, recursive })
}

/** Scan enabled folders for importable files and skipped nested files. */
export function scanImportFolders(): Promise<ImportFolderScan[]> {
  return invoke<ImportFolderScan[]>('agent_import_folders_scan')
}

/** Replace one client's grants; answers with the fresh status. */
export function agentClientSetGrants(
  clientId: string,
  grants: AgentGrants
): Promise<AgentAccessStatus> {
  return invoke<AgentAccessStatus>('agent_client_set_grants', { clientId, grants })
}

/** What an assistant asked to do with a processing job (D3). */
export type AgentApprovalAction =
  | { kind: 'start' }
  | { kind: 'resume' }
  | { kind: 'retry'; task_id: string | null; failed_only: boolean }
  | {
      kind: 'replace_text'
      item_id: string
      asset_id: string
      text_hash: string
      new_text_hash: string
    }
  | { kind: 'import_files'; collection_id: string; files: number; plan_hash: string }
  | { kind: 'delete_items'; item_ids: string[]; set_hash: string }
  | { kind: 'delete_collection'; collection_id: string; set_hash: string }
  | { kind: 'open_page'; url: string | null; query: string | null; new_tab: boolean }
  | {
      kind: 'research_start'
      question: string
      alcance: string
      max_llm_calls: number
      max_cost_cents: number | null
      modalidad: string
      request_hash: string
    }

/**
 * What deleting a request's scope would remove, as the dialog says it. The
 * documents with recognized text are counted apart so their loss can be named.
 */
export interface AgentDeleteImpact {
  documents: number
  pages: number
  notes: number
  annotations: number
  documentsWithText: number
}

/** One file of an import request: name, optional root-relative path, kind and size. */
export interface AgentImportFile {
  name: string
  relativePath?: string
  kind: 'image' | 'pdf' | 'audio'
  sizeBytes: number
}

/** What an approved import did, file by file. */
export interface AgentImportResult {
  collectionId: string
  imported: Array<{ name: string; itemId: string; title: string }>
  skipped: Array<{ name: string; reason: string }>
}

export type AgentApprovalStatus = 'pending' | 'approved' | 'failed' | 'rejected' | 'expired'

/**
 * A request for paid work, waiting for the owner. Bound to the client, the job
 * and the job revision the assistant saw; it carries names and counts only.
 */
export interface AgentApproval {
  id: string
  clientId: string
  clientName: string
  action: AgentApprovalAction
  jobId: string
  revision: number
  operations: string[]
  collections: string[]
  files: number
  status: AgentApprovalStatus
  /** Unix milliseconds. */
  createdAt: number
  expiresAt: number
  decidedAt: number | null
  /** Why an approved action did not run. */
  failure: string | null
  /** The start of a proposed text (`replace_text`). */
  preview: string | null
  /** The files an import would bring in (`import_files`). */
  importFiles: AgentImportFile[] | null
  /** What deleting the scope would remove (`delete_items`, `delete_collection`). */
  deleteImpact: AgentDeleteImpact | null
  /** The first titles the delete would remove (`documentTitles`); `files` says how many. */
  documentTitles: string[] | null
  /** What an approved import did. */
  importResult: AgentImportResult | null
}

/** The event the backend emits whenever the approvals change. */
export const AGENT_APPROVALS_CHANGED_EVENT = 'agent-approvals:changed'

/** The requests waiting for the owner, oldest first. */
export function agentApprovalsPending(): Promise<AgentApproval[]> {
  return invoke<AgentApproval[]>('agent_approvals_pending')
}

/** The owner's answer; approving runs the action once. */
export function agentApprovalDecide(approvalId: string, approve: boolean): Promise<AgentApproval> {
  return invoke<AgentApproval>('agent_approval_decide', { approvalId, approve })
}

/** The connector binary every assistant config names. */
export const CONNECTOR_COMMAND = 'entropia-agent-connector'

/**
 * Where the app found the connector this build installed (D15).
 *
 * `bundled` is a file next to the app executable (NSIS/MSI, .deb, macOS
 * `.app`); `msix_alias` is the Store package's execution alias, because the
 * packaged path inside WindowsApps cannot be launched from a normal command
 * line; `missing` means this build carried none.
 */
export interface ConnectorLocation {
  installed: boolean
  /** An absolute path, the alias name, or `null` when nothing was found. */
  path: string | null
  kind: 'bundled' | 'msix_alias' | 'missing'
}

/** The answer for a build without the connector: recipes keep the bare command. */
export const NO_CONNECTOR: ConnectorLocation = {
  installed: false,
  path: null,
  kind: 'missing',
}

/** What the panel shows for `agent_connector_location`. */
export function agentConnectorLocation(): Promise<ConnectorLocation> {
  return invoke<ConnectorLocation>('agent_connector_location')
}

/** Pair and register in one backend-owned operation, including failure rollback. */
export function agentAssistantConnect(
  assistant: ConnectorRecipeId,
  name: string
): Promise<CreatedAgentClient> {
  return invoke<CreatedAgentClient>('agent_assistant_connect', { assistant, name })
}

/** What the panel shows for `agent_access_status`. */
export function agentAccessStatus(): Promise<AgentAccessStatus> {
  return invoke<AgentAccessStatus>('agent_access_status')
}

/** Flip the switch; the backend persists it and starts or stops the endpoint. */
export function agentAccessSetEnabled(enabled: boolean): Promise<AgentAccessStatus> {
  return invoke<AgentAccessStatus>('agent_access_set_enabled', { enabled })
}

/** Pair an assistant. The name is normalized here, once, before it leaves. */
export function agentClientCreate(name: string): Promise<CreatedAgentClient> {
  return invoke<CreatedAgentClient>('agent_client_create', { name: name.trim() })
}

/** Revoke a paired assistant; its token stops working on the next request. */
export function agentClientRevoke(clientId: string): Promise<AgentAccessStatus> {
  return invoke<AgentAccessStatus>('agent_client_revoke', { clientId })
}

/**
 * The program a config names, before any shell quoting: the installed path when
 * there is one, the bare command otherwise.
 */
export function connectorProgram(location?: ConnectorLocation | null): string {
  return location?.installed && location.path ? location.path : CONNECTOR_COMMAND
}

/** A Windows install path: a drive letter, then a separator. */
export function isWindowsProgram(program: string): boolean {
  return /^[A-Za-z]:[\\/]/.test(program)
}

/**
 * Quote a program for the shell the person will paste it into.
 *
 * The location carries the platform implicitly: a Windows path starts with a
 * drive letter, and the lines target PowerShell, the default Windows shell. A
 * double-quoted string there still expands `$name` and `$(...)`, so the path goes
 * in single quotes, which are literal; an embedded single quote (PowerShell also
 * counts the typographic ones) is doubled. Anything with spaces, accents or
 * quotes in a POSIX path goes in single quotes too, where only `'` itself needs
 * escaping. A bare command and a plain path stay untouched, so the common line
 * is exactly what it always was.
 */
export function shellQuote(program: string): string {
  if (isWindowsProgram(program))
    return `'${program.replace(/['\u2018\u2019\u201A\u201B]/g, '$&$&')}'`
  if (/^[\w./-]+$/.test(program)) return program
  return `'${program.replace(/'/g, `'\\''`)}'`
}

/**
 * The connector invocation: the client id is the only credential-ish value a
 * config carries, and it is useless without the keyring entry the app wrote.
 * PowerShell parses a quoted path followed by arguments as an expression, so a
 * Windows path takes the call operator; the `claude mcp add … --` lines pass the
 * quoted path as a plain argument and must not.
 */
export function connectorInvocation(
  clientId: string,
  location?: ConnectorLocation | null,
  profile: string | null = null
): string {
  const program = connectorProgram(location)
  const call = isWindowsProgram(program) ? '& ' : ''
  return `${call}${shellQuote(program)} ${connectorArgs(clientId, profile).map(shellQuote).join(' ')}`
}

function connectorArgs(clientId: string, profile: string | null): string[] {
  return ['--client', clientId, ...(profile ? ['--profile', profile] : [])]
}

/**
 * How each supported client names the connector. `command` entries are the
 * one-line CLI form; `config` entries are a minimal JSON block — command and
 * args only, no headers, no environment, no token — to paste into the client's
 * own configuration file.
 */
export type ConnectorRecipeId =
  'claude' | 'codex' | 'opencode' | 'pi' | 'antigravity' | 'gemini' | 'copilot' | 'cursor'

/** TOML basic strings escape all forbidden controls, including DEL. */
function tomlString(value: string): string {
  return JSON.stringify(value).replace(/\u007f/g, '\\u007f')
}

/** A self-contained, secret-free setup request; independent of the current UI locale. */
export function agentSetupInstruction({
  program,
  clientId,
  profile,
  name,
  lang,
}: {
  program: string
  clientId: string
  profile: string | null
  name: string
  lang: string
}): string {
  const copy = agentSetupCopy[lang === 'es' ? 'es' : 'en']
  const args = connectorArgs(clientId, profile)
  const location: ConnectorLocation = { installed: true, path: program, kind: 'bundled' }
  const recipes = connectorRecipes(clientId, location, profile)
  const command = [program, ...args].map(shellQuote).join(' ')
  const check = `${isWindowsProgram(program) ? '& ' : ''}${shellQuote(program)} --check ${args.map(shellQuote).join(' ')}`
  return [
    `${copy.intro} (${JSON.stringify(name)})`,
    copy.formats,
    copy.secrets,
    `\`\`\`json\n${recipes.find((recipe) => recipe.id === 'pi')!.line}\n\`\`\``,
    `\`\`\`toml\n[mcp_servers.entropia]\ncommand = ${tomlString(program)}\nargs = [${args.map(tomlString).join(', ')}]\n\`\`\``,
    `Claude Code:\n\`\`\`\nclaude mcp add -s user entropia -- ${command}\n\`\`\``,
    `Codex:\n\`\`\`\ncodex mcp add entropia -- ${command}\n\`\`\``,
    copy.verify,
    `\`\`\`${isWindowsProgram(program) ? 'powershell' : 'sh'}\n${check}\n\`\`\``,
  ].join('\n\n')
}

export interface ConnectorRecipe {
  id: ConnectorRecipeId
  label: string
  kind: 'command' | 'config'
  line: string
}

/** One ready-to-copy line per supported client, in a stable order. */
export function connectorRecipes(
  clientId: string,
  location?: ConnectorLocation | null,
  profile: string | null = null
): ConnectorRecipe[] {
  const program = connectorProgram(location)
  const clientArgs = connectorArgs(clientId, profile)
  const command = [program, ...clientArgs].map(shellQuote).join(' ')
  // JSON strings are escaped by the serializer, never by hand: a Windows path
  // arrives at the client with its backslashes and non-ASCII intact.
  const args = JSON.stringify([program, ...clientArgs])
  const mcpServers = (entry: Record<string, unknown>) =>
    JSON.stringify({ mcpServers: { entropia: entry } })
  return [
    {
      id: 'claude',
      label: 'Claude Code',
      kind: 'command',
      // `claude mcp add` refuses a name it already knows in the local scope, and
      // a user-scope entry does not shadow a local one, so a registration made
      // before a revoke keeps the old client id and its dead credential. Both
      // scopes go first, then the entry lands at user scope so it works from any
      // folder; `;` continues when there was nothing to remove, in bash and in
      // PowerShell. Codex needs none of this: `codex mcp add` overwrites.
      line: `claude mcp remove entropia -s user; claude mcp remove entropia -s local; claude mcp add -s user entropia -- ${command}`,
    },
    {
      id: 'codex',
      label: 'Codex',
      kind: 'command',
      line: `codex mcp add entropia -- ${command}`,
    },
    {
      id: 'opencode',
      label: 'OpenCode',
      kind: 'config',
      // OpenCode names the whole invocation in `command` (program plus args).
      line: `{"mcp":{"entropia":{"type":"local","command":${args}}}}`,
    },
    {
      id: 'pi',
      label: 'Pi',
      kind: 'config',
      // Pi follows the common MCP shape: program in `command`, arguments apart.
      line: `{"mcpServers":{"entropia":{"command":${JSON.stringify(program)},"args":${JSON.stringify(clientArgs)}}}}`,
    },
    {
      id: 'antigravity',
      label: 'Antigravity',
      kind: 'config',
      // `~/.gemini/config/mcp_config.json`.
      line: mcpServers({ command: program, args: clientArgs }),
    },
    {
      id: 'gemini',
      label: 'Gemini CLI / Code Assist',
      kind: 'config',
      // `~/.gemini/settings.json`, shared by Gemini CLI and Gemini Code Assist.
      line: mcpServers({ command: program, args: clientArgs }),
    },
    {
      id: 'copilot',
      label: 'GitHub Copilot',
      kind: 'config',
      // `~/.copilot/mcp-config.json`; `tools` is spelled out because the `*`
      // default is documented only for `copilot mcp add`.
      line: mcpServers({ type: 'stdio', command: program, args: clientArgs, tools: ['*'] }),
    },
    {
      id: 'cursor',
      label: 'Cursor',
      kind: 'config',
      // `~/.cursor/mcp.json`; Cursor requires `type`.
      line: mcpServers({ type: 'stdio', command: program, args: clientArgs }),
    },
  ]
}
