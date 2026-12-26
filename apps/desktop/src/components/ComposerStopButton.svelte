<script lang="ts">
  import { Button } from '@entropia/ui'

  interface Props {
    label: string
    /** The stop was asked for: it keeps its colour and its arc until it lands. */
    stopping?: boolean
    onstop: () => void
  }

  let { label, stopping = false, onstop }: Props = $props()
</script>

<!-- Takes the send button's place while an answer is pending. Its look lives in
     chat-composer.css, next to the send button it alternates with. -->
<Button
  variant="danger"
  iconOnly
  class="chat-composer__stop"
  title={label}
  aria-label={label}
  aria-busy={stopping}
  onclick={() => {
    if (!stopping) onstop()
  }}
>
  <span class="chat-composer__stop-mark" aria-hidden="true"></span>
</Button>
