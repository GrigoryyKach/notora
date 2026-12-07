<script lang="ts" module>
  // Line icons from Lucide (lucide-static 1.88.0, ISC), original 24x24 elements. The map is in lucide.ts.
  export { LUCIDE } from './lucide';
</script>

<script lang="ts">
  import { LUCIDE } from './lucide';
  let { name, size = 16, strokeWidth = 1.8 }: { name: string; size?: number; strokeWidth?: number } = $props();
</script>

<svg class="icon" width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width={strokeWidth} stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{@html LUCIDE[name] ?? LUCIDE.file}</svg>
