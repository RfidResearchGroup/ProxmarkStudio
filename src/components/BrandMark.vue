<script setup lang="ts">
import { computed } from 'vue'

// public/brand-icon.png is a 256px export of assets/app-icon.png, kept in sync
// with the launcher icon so the in-app mark matches the store listing.

const props = defineProps<{
  size?: number
}>()

const dimension = computed(() => props.size ?? 34)
</script>

<template>
  <img
    class="brand-mark"
    src="/brand-icon.png"
    :width="dimension"
    :height="dimension"
    :style="{ width: `${dimension}px`, height: `${dimension}px` }"
    alt=""
    aria-hidden="true"
    draggable="false"
  />
</template>

<style scoped>
.brand-mark {
  display: block;
  flex: none;
  border-radius: 23%;
  user-select: none;
}
</style>
