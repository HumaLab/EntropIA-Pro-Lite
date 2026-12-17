import { invoke } from '@tauri-apps/api/core'
import { writable } from 'svelte/store'
import { SOCIAL_THREAD_METADATA_KEY } from './item-metadata'

/**
 * Posts, news notes and readers' comments from files already on disk
 * (src-tauri/src/corpus/social.rs). Each thread becomes one document: the post
 * on its first page and one comment per page after it.
 *
 * Formats read:
 * - the pulso collection (`publicaciones.json` + `comentarios.json`, Facebook
 *   or Instagram), both files picked together;
 * - the «FB Comment Scraper» browser extension (`{posts: [...]}` or one post);
 * - an X (Twitter) archive `tweets.js`, or a plain JSON array of tweets;
 * - any CSV with a text column (texto, text, comentario...).
 */

export interface SocialComment {
  id: string | null
  author: string | null
  published: string | null
  reactions: number | null
  replyTo: string | null
  url: string | null
  text: string
}

export interface SocialThread {
  key: string
  platform: string
  source: string
  title: string
  author: string | null
  published: string | null
  url: string | null
  linkedUrl: string | null
  reactions: number | null
  text: string
  comments: SocialComment[]
}

export interface SocialFile {
  name: string
  text: string
}

export interface SocialImportResult {
  imported: Array<{ itemId: string; title: string; comments: number }>
  duplicates: number
  failed: string[]
}

type Json = Record<string, unknown>

const TITLE_MAX = 120

function str(value: unknown): string | null {
  if (typeof value === 'number') return String(value)
  if (typeof value !== 'string') return null
  const trimmed = value.trim()
  return trimmed === '' ? null : trimmed
}

function num(value: unknown): number | null {
  const n = typeof value === 'string' ? Number(value) : value
  return typeof n === 'number' && Number.isFinite(n) ? n : null
}

function firstLine(text: string): string {
  const line = text.split('\n').find((l) => l.trim() !== '') ?? ''
  const clean = line.trim()
  return clean.length > TITLE_MAX ? `${clean.slice(0, TITLE_MAX - 1)}…` : clean
}

function platformOf(url: string | null, fallback: string): string {
  if (!url) return fallback
  if (/(^|\.)facebook\.com|fb\.watch/i.test(url)) return 'facebook'
  if (/(^|\.)instagram\.com/i.test(url)) return 'instagram'
  if (/(^|\.)(twitter|x)\.com/i.test(url)) return 'x'
  return fallback
}

const PLATFORM_LABEL: Record<string, string> = {
  facebook: 'Facebook',
  instagram: 'Instagram',
  x: 'X',
  web: 'la web',
}

function titleFor(text: string, author: string | null, platform: string): string {
  return firstLine(text) || `Publicación de ${author ?? PLATFORM_LABEL[platform] ?? platform}`
}

/**
 * Replies go right after the comment they answer; everything else by date.
 * `parentOf` names the comment a reply answers.
 */
function threadOrder<T extends { id: string | null; published: string | null }>(
  comments: T[],
  parentOf: (comment: T) => string | null
): T[] {
  const byDate = [...comments].sort((a, b) => (a.published ?? '').localeCompare(b.published ?? ''))
  const ids = new Set(byDate.map((c) => c.id).filter(Boolean))
  const children = new Map<string, T[]>()
  const roots: T[] = []
  for (const comment of byDate) {
    const parent = parentOf(comment)
    if (parent && ids.has(parent) && parent !== comment.id) {
      children.set(parent, [...(children.get(parent) ?? []), comment])
    } else {
      roots.push(comment)
    }
  }
  const ordered: T[] = []
  const seen = new Set<T>()
  const visit = (comment: T) => {
    if (seen.has(comment)) return
    seen.add(comment)
    ordered.push(comment)
    for (const child of children.get(comment.id ?? '') ?? []) visit(child)
  }
  roots.forEach(visit)
  // A reply loop has no root: keep its comments anyway.
  for (const comment of byDate) visit(comment)
  return ordered
}

// --- pulso (publicaciones.json + comentarios.json) ------------------------

function isPulsoPosts(values: Json[]): boolean {
  return values.length > 0 && values.every((v) => 'post_id' in v && !('comment_id' in v))
}

function isPulsoComments(values: Json[]): boolean {
  return values.length > 0 && values.every((v) => 'comment_id' in v && 'post_id' in v)
}

function pulsoThreads(posts: Json[], comments: Json[]): SocialThread[] {
  const postsById = new Map(posts.map((p) => [String(p.post_id), p]))
  const commentsByPost = new Map<string, Json[]>()
  for (const comment of comments) {
    if (!str(comment.texto)) continue
    const postId = String(comment.post_id)
    commentsByPost.set(postId, [...(commentsByPost.get(postId) ?? []), comment])
  }
  // With comments at hand, the posts that matter are the commented ones: the
  // collection keeps tens of thousands of posts nobody commented on.
  const postIds =
    comments.length > 0
      ? [...commentsByPost.keys()]
      : posts.filter((p) => !p.descarte && !p.descartado).map((p) => String(p.post_id))

  return postIds.map((postId) => {
    const post = postsById.get(postId) ?? {}
    const url = str(post.url)
    const platform = platformOf(url ?? str(commentsByPost.get(postId)?.[0]?.url), 'facebook')
    const author = str(post.pagina)
    const text = str(post.texto) ?? str(post.nota_titulo) ?? ''
    const raw = commentsByPost.get(postId) ?? []
    const authorById = new Map(
      raw.map((c) => [String(c.comment_id), str(c.autor_nombre) ?? str(c.autor)])
    )
    const parsed = raw.map((c) => ({
      id: String(c.comment_id),
      author: str(c.autor_nombre) ?? str(c.autor),
      published: str(c.fecha),
      reactions: num(c.reacciones),
      parent: str(c.padre_id),
      url: str(c.url),
      text: str(c.texto) ?? '',
    }))
    return {
      key: `${platform}:${postId}`,
      platform,
      source: 'pulso',
      title: str(post.nota_titulo) ?? titleFor(text, author, platform),
      author,
      published: str(post.fecha),
      url,
      linkedUrl: str(post.nota_url),
      reactions: num(post.reacciones),
      text,
      comments: threadOrder(parsed, (c) => c.parent).map(({ parent, ...c }) => ({
        ...c,
        replyTo: parent ? (authorById.get(parent) ?? null) : null,
      })),
    }
  })
}

// --- FB Comment Scraper ---------------------------------------------------

function fbScraperThreads(payload: Json): SocialThread[] | null {
  const entries = Array.isArray(payload.posts)
    ? (payload.posts as Json[])
    : 'post' in payload || 'comments' in payload
      ? [payload]
      : null
  if (!entries) return null
  return entries.map((entry, index) => {
    const post = (entry.post ?? {}) as Json
    const url = str(entry.url)
    const author = str(post.autor)
    const text = str(post.texto) ?? ''
    const comments = ((entry.comments ?? []) as Json[])
      .filter((c) => str(c.texto))
      .map((c) => ({
        id: null,
        author: str(c.autor),
        published: str(c.fecha),
        reactions: num(c.reacciones),
        replyTo: str(c.responde_a),
        url: str(c.autor_url),
        text: str(c.texto) ?? '',
      }))
    return {
      key: `facebook:${url ?? `${author ?? ''}:${text.slice(0, 200)}:${index}`}`,
      platform: platformOf(url, 'facebook'),
      source: 'fb-comment-scraper',
      title: titleFor(text, author, 'facebook'),
      author,
      published: str(post.fecha),
      url,
      linkedUrl: str(post.link_nota),
      reactions: num(post.reacciones),
      text,
      comments,
    }
  })
}

// --- X (Twitter) ----------------------------------------------------------

function tweetsOf(value: unknown): Json[] | null {
  if (!Array.isArray(value) || value.length === 0) return null
  const tweets = value.map((v) => ((v as Json).tweet ?? v) as Json)
  return tweets.every((t) => 'full_text' in t || ('text' in t && 'id_str' in t)) ? tweets : null
}

function xThreads(tweets: Json[]): SocialThread[] {
  const byId = new Map(tweets.map((t) => [String(t.id_str ?? t.id), t]))
  const rootOf = (tweet: Json): Json => {
    let current = tweet
    const seen = new Set<Json>()
    for (;;) {
      const parent = byId.get(String(current.in_reply_to_status_id_str ?? ''))
      if (!parent || seen.has(parent)) return current
      seen.add(current)
      current = parent
    }
  }
  const replies = new Map<Json, Json[]>()
  for (const tweet of tweets) {
    const root = rootOf(tweet)
    if (root !== tweet) replies.set(root, [...(replies.get(root) ?? []), tweet])
  }
  const author = (t: Json) =>
    str((t.user as Json | undefined)?.screen_name) ?? str(t.screen_name) ?? str(t.username)
  const date = (t: Json) => {
    const raw = str(t.created_at)
    const parsed = raw ? new Date(raw) : null
    return parsed && !Number.isNaN(parsed.getTime()) ? parsed.toISOString() : raw
  }
  return tweets
    .filter((t) => rootOf(t) === t)
    .map((root) => {
      const id = String(root.id_str ?? root.id)
      const text = str(root.full_text) ?? str(root.text) ?? ''
      const parsed = (replies.get(root) ?? []).map((t) => ({
        id: String(t.id_str ?? t.id),
        author: author(t),
        published: date(t),
        reactions: num(t.favorite_count),
        parent: str(t.in_reply_to_status_id_str),
        url: null,
        text: str(t.full_text) ?? str(t.text) ?? '',
      }))
      return {
        key: `x:${id}`,
        platform: 'x',
        source: 'x-archive',
        title: titleFor(text, author(root), 'x'),
        author: author(root),
        published: date(root),
        url: author(root) ? `https://x.com/${author(root)}/status/${id}` : null,
        linkedUrl: null,
        reactions: num(root.favorite_count),
        text,
        comments: threadOrder(parsed, (c) => c.parent).map(({ parent, ...c }) => ({
          ...c,
          replyTo: parent ? author(byId.get(parent) ?? {}) : null,
        })),
      }
    })
}

// --- CSV --------------------------------------------------------------------

/** RFC 4180: quoted fields, doubled quotes, line breaks inside quotes. */
export function parseCsv(text: string): string[][] {
  const delimiter =
    (text.split('\n')[0]?.match(/;/g)?.length ?? 0) >
    (text.split('\n')[0]?.match(/,/g)?.length ?? 0)
      ? ';'
      : ','
  const rows: string[][] = []
  let row: string[] = []
  let field = ''
  let quoted = false
  for (let i = 0; i < text.length; i++) {
    const c = text[i]
    if (quoted) {
      if (c === '"' && text[i + 1] === '"') {
        field += '"'
        i++
      } else if (c === '"') quoted = false
      else field += c
    } else if (c === '"') quoted = true
    else if (c === delimiter) {
      row.push(field)
      field = ''
    } else if (c === '\n' || c === '\r') {
      if (c === '\r' && text[i + 1] === '\n') i++
      row.push(field)
      rows.push(row)
      row = []
      field = ''
    } else field += c
  }
  if (field !== '' || row.length > 0) {
    row.push(field)
    rows.push(row)
  }
  return rows.filter((r) => r.some((f) => f.trim() !== ''))
}

const CSV_COLUMNS = {
  text: [
    'texto',
    'text',
    'comentario',
    'comment',
    'contenido',
    'content',
    'body',
    'message',
    'mensaje',
  ],
  author: ['autor', 'author', 'usuario', 'user', 'username', 'nombre', 'name'],
  date: ['fecha', 'date', 'created_at', 'timestamp', 'hora'],
  url: ['enlace', 'url', 'link'],
  reactions: ['reacciones', 'reactions', 'likes', 'me_gusta', 'favorite_count'],
  replyTo: ['responde_a', 'reply_to', 'en_respuesta_a'],
  post: [
    'nota',
    'publicacion',
    'publicación',
    'post',
    'post_url',
    'post_id',
    'conversation_id',
    'nota_url',
  ],
}

function csvThreads(name: string, text: string): SocialThread[] | null {
  const [header, ...rows] = parseCsv(text.replace(/^\uFEFF/, ''))
  if (!header) return null
  const names = header.map((h) => h.trim().toLowerCase())
  const column = (candidates: string[]) => names.findIndex((n) => candidates.includes(n))
  const at = Object.fromEntries(
    Object.entries(CSV_COLUMNS).map(([key, candidates]) => [key, column(candidates)])
  ) as Record<keyof typeof CSV_COLUMNS, number>
  if (at.text < 0) return null
  const cell = (row: string[], index: number) => (index >= 0 ? str(row[index]) : null)
  const fileTitle = name.replace(/\.[^.]+$/, '')
  const groups = new Map<string, string[][]>()
  for (const row of rows) {
    if (!cell(row, at.text)) continue
    const group = cell(row, at.post) ?? fileTitle
    groups.set(group, [...(groups.get(group) ?? []), row])
  }
  return [...groups.entries()].map(([group, groupRows]) => {
    const isUrl = /^https?:\/\//i.test(group)
    return {
      key: `csv:${name}:${group}`,
      platform: platformOf(isUrl ? group : cell(groupRows[0]!, at.url), 'web'),
      source: 'csv',
      title: group,
      author: null,
      published: null,
      url: isUrl ? group : null,
      linkedUrl: null,
      reactions: null,
      text: '',
      comments: groupRows.map((row) => ({
        id: null,
        author: cell(row, at.author),
        published: cell(row, at.date),
        reactions: num(cell(row, at.reactions)),
        replyTo: cell(row, at.replyTo),
        url: cell(row, at.url),
        text: cell(row, at.text) ?? '',
      })),
    }
  })
}

// --- dispatch ---------------------------------------------------------------

function parseJson(text: string): unknown {
  // An X archive wraps its array: `window.YTD.tweets.part0 = [ ... ]`.
  const unwrapped = text.replace(/^\uFEFF/, '').replace(/^\s*window\.[\w.]+\s*=\s*/, '')
  return JSON.parse(unwrapped)
}

export class UnknownSocialFormatError extends Error {
  constructor(readonly fileName: string) {
    super(fileName)
  }
}

/**
 * Every thread in the files picked together. A pulso pair (posts + comments)
 * is read as one source; an unknown file throws {@link UnknownSocialFormatError}.
 */
export function parseSocialFiles(files: SocialFile[]): SocialThread[] {
  const threads: SocialThread[] = []
  const pulsoPosts: Json[] = []
  const pulsoComments: Json[] = []
  for (const file of files) {
    if (/\.csv$/i.test(file.name)) {
      const parsed = csvThreads(file.name, file.text)
      if (!parsed) throw new UnknownSocialFormatError(file.name)
      threads.push(...parsed)
      continue
    }
    let value: unknown
    try {
      value = parseJson(file.text)
    } catch {
      throw new UnknownSocialFormatError(file.name)
    }
    const tweets = tweetsOf(value)
    if (tweets) {
      threads.push(...xThreads(tweets))
      continue
    }
    if (value && typeof value === 'object' && !Array.isArray(value)) {
      const values = Object.values(value as Json).filter(
        (v): v is Json => !!v && typeof v === 'object' && !Array.isArray(v)
      )
      if (isPulsoComments(values)) {
        pulsoComments.push(...values)
        continue
      }
      if (isPulsoPosts(values)) {
        pulsoPosts.push(...values)
        continue
      }
      const scraper = fbScraperThreads(value as Json)
      if (scraper) {
        threads.push(...scraper)
        continue
      }
    }
    throw new UnknownSocialFormatError(file.name)
  }
  if (pulsoPosts.length > 0 || pulsoComments.length > 0) {
    threads.push(...pulsoThreads(pulsoPosts, pulsoComments))
  }
  return threads
}

/**
 * The import running now, for the footer (`SocialImportIndicator.svelte`) and
 * for the collection when the person comes back to it. `null` when idle.
 */
export interface SocialImportProgress {
  collectionId: string
  collectionName: string
  done: number
  total: number
}

export const socialImportProgress = writable<SocialImportProgress | null>(null)

/** Threads sent per request: progress shows, and no request carries a whole archive. */
const BATCH = 10

/** Half of an emoji (a UTF-16 surrogate without its pair). */
const LONE_SURROGATE = /[\uD800-\uDBFF](?![\uDC00-\uDFFF])|(?<![\uD800-\uDBFF])[\uDC00-\uDFFF]/g

/**
 * Scrapers cut texts mid-emoji, and so does a title cut at its maximum. Rust's
 * JSON parser rejects half an emoji ("unexpected end of hex escape") and the
 * whole batch fails, so each half becomes U+FFFD before it leaves.
 */
export function wellFormedThreads(threads: SocialThread[]): SocialThread[] {
  return JSON.parse(
    JSON.stringify(threads, (_key, value: unknown) =>
      typeof value === 'string' ? value.replace(LONE_SURROGATE, '\uFFFD') : value
    )
  ) as SocialThread[]
}

export async function importSocialThreads(
  collectionId: string,
  collectionName: string,
  threads: SocialThread[]
): Promise<SocialImportResult> {
  const total: SocialImportResult = { imported: [], duplicates: 0, failed: [] }
  const progress = (done: number) =>
    socialImportProgress.set({ collectionId, collectionName, done, total: threads.length })
  progress(0)
  try {
    for (let start = 0; start < threads.length; start += BATCH) {
      const result = await invoke<SocialImportResult>('corpus_import_social', {
        collectionId,
        threads: wellFormedThreads(threads.slice(start, start + BATCH)),
      })
      total.imported.push(...result.imported)
      total.duplicates += result.duplicates
      total.failed.push(...result.failed)
      progress(Math.min(start + BATCH, threads.length))
    }
  } finally {
    socialImportProgress.set(null)
  }
  return total
}

/** A comment as the item metadata keeps it (`__entropia_social.comments`). */
export interface StoredSocialComment {
  page: number
  author: string | null
  published: string | null
  reactions: number | null
  replyTo: string | null
  url: string | null
}

export interface StoredSocialThread {
  platform: string
  author: string | null
  published: string | null
  url: string | null
  linkedUrl: string | null
  reactions: number | null
  comments: StoredSocialComment[]
}


/** The thread an item's metadata describes, or null when it is not one. */
export function readSocialThread(metadata: string | null | undefined): StoredSocialThread | null {
  if (!metadata) return null
  let parsed: unknown
  try {
    parsed = JSON.parse(metadata)
  } catch {
    return null
  }
  const raw = (parsed as Record<string, unknown> | null)?.[SOCIAL_THREAD_METADATA_KEY]
  if (!raw || typeof raw !== 'object') return null
  const thread = raw as Record<string, unknown>
  const comments = Array.isArray(thread.comments) ? thread.comments : []
  return {
    platform: str(thread.platform) ?? '',
    author: str(thread.author),
    published: str(thread.published),
    url: str(thread.url),
    linkedUrl: str(thread.linkedUrl),
    reactions: num(thread.reactions),
    comments: comments
      .filter((c): c is Record<string, unknown> => !!c && typeof c === 'object')
      .map((c, index) => ({
        page: num(c.page) ?? index + 2,
        author: str(c.author),
        published: str(c.published),
        reactions: num(c.reactions),
        replyTo: str(c.replyTo),
        url: str(c.url),
      })),
  }
}
