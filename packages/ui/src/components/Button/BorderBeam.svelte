<!--
  A short light trail running round its parent's border while work is in
  progress. Decorative only: the parent says it is busy (aria-busy) and must be
  `position: relative`. It sits over the border, so the parent keeps its size
  and its content never moves.

  Each trail segment is a dash of length L on a path of length 100. They all
  run the same fixed keyframes, and each starts (100 - L)% of a lap ahead, so
  every segment ends at one shared head: the shortest is the brightest.
-->
<script lang="ts">
  // Decorative only: no props, no state.
</script>

<svg class="border-beam" aria-hidden="true" focusable="false">
  <rect class="border-beam__glow" pathLength="100" />
  <rect class="border-beam__tail border-beam__tail--far" pathLength="100" />
  <rect class="border-beam__tail border-beam__tail--mid" pathLength="100" />
  <rect class="border-beam__tail border-beam__tail--near" pathLength="100" />
  <rect class="border-beam__head" pathLength="100" />
</svg>

<style>
  .border-beam {
    --border-beam-period: 1.9s;
    position: absolute;
    inset: -1px;
    width: calc(100% + 2px);
    height: calc(100% + 2px);
    overflow: visible;
    pointer-events: none;
  }

  .border-beam rect {
    x: 0.75px;
    y: 0.75px;
    width: calc(100% - 1.5px);
    height: calc(100% - 1.5px);
    rx: var(--radius-control);
    fill: none;
    stroke-linecap: round;
    /* Longhands on purpose: this rule outranks each segment's class, and the
       `animation` shorthand would reset their delays to 0. The
       segments would then share their back end, and the bright head trail
       behind the beam instead of leading it. */
    animation-name: border-beam-run;
    animation-duration: var(--border-beam-period);
    animation-timing-function: linear;
    animation-iteration-count: infinite;
  }

  .border-beam__glow {
    stroke: var(--color-accent);
    stroke-width: 4;
    stroke-dasharray: 14 86;
    animation-delay: calc(var(--border-beam-period) * -0.86);
    filter: blur(2.5px);
    opacity: 0.55;
  }

  .border-beam__tail {
    stroke: var(--color-accent);
    stroke-width: 1.5;
  }

  .border-beam__tail--far {
    stroke-dasharray: 22 78;
    animation-delay: calc(var(--border-beam-period) * -0.78);
    opacity: 0.18;
  }

  .border-beam__tail--mid {
    stroke-dasharray: 14 86;
    animation-delay: calc(var(--border-beam-period) * -0.86);
    opacity: 0.4;
  }

  .border-beam__tail--near {
    stroke-dasharray: 8 92;
    animation-delay: calc(var(--border-beam-period) * -0.92);
    opacity: 0.75;
  }

  .border-beam__head {
    stroke: var(--color-text-primary);
    stroke-width: 1.8;
    stroke-dasharray: 3 97;
    animation-delay: calc(var(--border-beam-period) * -0.97);
  }

  /* Fixed numbers on purpose: with var() inside calc() here the browser did
     not interpolate, and the beam jumped between two offsets that are the
     same point of the path, standing still. */
  @keyframes border-beam-run {
    from {
      stroke-dashoffset: 0;
    }
    to {
      stroke-dashoffset: -100;
    }
  }

  /* Without motion: the whole border lit, still. */
  @media (prefers-reduced-motion: reduce) {
    .border-beam rect {
      animation: none;
    }

    .border-beam__tail,
    .border-beam__head {
      display: none;
    }

    .border-beam__glow {
      stroke-dasharray: none;
      stroke-width: 2.5;
      filter: blur(1.5px);
      opacity: 0.45;
    }
  }
</style>
