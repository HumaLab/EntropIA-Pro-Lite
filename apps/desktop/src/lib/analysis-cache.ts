// One LRU for all analysis views. Evict a collection as a unit, not four
// different sets of three collections. Charges estimate retained JS payloads.
const MAX_COLLECTIONS = 3
const MAX_BYTES = 64 * 1024 * 1024
interface Entry {
  value: unknown
  bytes: number
}
const recent = new Map<string, Map<symbol, Entry>>()
let retained = 0

function touch(id: string) {
  const parts = recent.get(id)
  if (parts) {
    recent.delete(id)
    recent.set(id, parts)
  }
  return parts
}

/** A private key keeps each view's result type paired with its writer. */
export function analysisSlot<T>() {
  const key = Symbol()
  return {
    get(id: string): T | undefined {
      return touch(id)?.get(key)?.value as T | undefined
    },
    /** Optional derived results must not displace the inputs they speed up. */
    setIfFits(id: string, value: T, bytes: number) {
      const parts = recent.get(id)
      if (!parts && recent.size >= MAX_COLLECTIONS) return
      if (retained - (parts?.get(key)?.bytes ?? 0) + bytes <= MAX_BYTES) {
        this.set(id, value, bytes)
      }
    },
    set(id: string, value: T, bytes: number) {
      if (bytes > MAX_BYTES) return
      const parts = touch(id) ?? new Map<symbol, Entry>()
      retained += bytes - (parts.get(key)?.bytes ?? 0)
      parts.set(key, { value, bytes })
      recent.set(id, parts)
      for (const [oldest, entries] of recent) {
        if (recent.size <= MAX_COLLECTIONS && retained <= MAX_BYTES) break
        for (const entry of entries.values()) retained -= entry.bytes
        recent.delete(oldest)
      }
    },
  }
}

export function textBytes(texts: string[]) {
  return texts.reduce((sum, text) => sum + 32 + 2 * text.length, 0)
}
