<script lang="ts">
  // The app symbol of Scry (crystal ball, shared Latinum symbol set) as a line icon. Same
  // signature as the Lucide components, so Icon.svelte can use it for the builtin `scry` icon.
  let { size = 24, strokeWidth = 1.75 }: { size?: number; strokeWidth?: number } = $props();
  // The symbol lives on the 108 grid of the app icons; this view box shows 56 units of it.
  const UNITS_PER_PX = 56 / 24;
</script>

<svg
  xmlns="http://www.w3.org/2000/svg"
  width={size}
  height={size}
  viewBox="26 25 56 56"
  fill="none"
  stroke="currentColor"
  stroke-width={strokeWidth * UNITS_PER_PX}
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
>
  <circle cx="54" cy="48.4" r="17.6" />
  <path d="M43.6 48.4A10.4 10.4 0 0 1 48.4 39.6" />
  <rect x="41.2" y="68.4" width="25.6" height="7.2" rx="2.4" />
  <circle cx="60.4" cy="42.8" r="2.72" fill="currentColor" stroke="none" />
</svg>
