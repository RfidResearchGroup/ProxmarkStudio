<script setup lang="ts">
defineProps<{
  size?: number
}>()
</script>

<template>
  <svg
    :width="size ?? 34"
    :height="size ?? 34"
    viewBox="0 0 40 40"
    fill="none"
    xmlns="http://www.w3.org/2000/svg"
    aria-hidden="true"
  >
    <rect x="0.5" y="0.5" width="39" height="39" rx="10" fill="var(--accent)" />
    <rect
      x="0.5"
      y="0.5"
      width="39"
      height="39"
      rx="10"
      stroke="currentColor"
      stroke-opacity="0.16"
    />
    <path
      d="M11.5 12.2h9.2c4.2 0 7.1 2.6 7.1 6.4 0 3.9-2.9 6.5-7.1 6.5h-4.3v4.2h-4.9V12.2Zm4.9 3.9v5.2h4c1.8 0 2.9-1 2.9-2.7 0-1.6-1.1-2.5-2.9-2.5h-4Z"
      fill="var(--accent-contrast)"
      fill-opacity="0.95"
    />
  </svg>
</template>
