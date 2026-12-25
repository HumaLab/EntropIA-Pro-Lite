// One LRU for all analysis views. Charges estimate retained JS payloads.
const MAX_COLLECTIONS = 3
const MAX_BYTES = 64 * 1024 * 1024
interface Entry {
  optional: boolean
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

  function store(id: string, entry: Entry) {
    const parts = touch(id) ?? new Map<symbol, Entry>()
    retained += entry.bytes - (parts.get(key)?.bytes ?? 0)
    parts.delete(key)
    parts.set(key, entry)
    recent.set(id, parts)
    for (const [oldest, entries] of recent) {
      if (recent.size <= MAX_COLLECTIONS && retained <= MAX_BYTES) break
      if (oldest === id) {
        // Only this collection remains. Drop optional indexes first, then the
        // oldest writes. The incoming part fits on its own and was added last.
        const victims = [...entries].sort(([, a], [, b]) => Number(b.optional) - Number(a.optional))
        for (const [slot, victim] of victims) {
          if (retained <= MAX_BYTES) break
          retained -= victim.bytes
          entries.delete(slot)
        }
        break
      }
      for (const part of entries.values()) retained -= part.bytes
      recent.delete(oldest)
    }
  }

  return {
    get(id: string): T | undefined {
      return touch(id)?.get(key)?.value as T | undefined
    },
    /** Optional derived results must not displace the inputs they speed up. */
    setIfFits(id: string, value: T, bytes: number) {
      const parts = recent.get(id)
      if (!parts && recent.size >= MAX_COLLECTIONS) return
      if (retained - (parts?.get(key)?.bytes ?? 0) + bytes <= MAX_BYTES) {
        store(id, { value, bytes, optional: true })
      }
    },
    set(id: string, value: T, bytes: number) {
      if (bytes > MAX_BYTES) return
      store(id, { value, bytes, optional: false })
    },
  }
}

export function textBytes(texts: string[]) {
  return texts.reduce((sum, text) => sum + 32 + 2 * text.length, 0)
}
