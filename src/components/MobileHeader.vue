<script setup lang="ts">
import { useRoute } from 'vue-router'
import { ChevronRight, Terminal } from 'lucide-vue-next'
import BrandMark from './BrandMark.vue'
import { useConnectionStore } from '@/stores/connection'
import { useSettingsStore } from '@/stores/settings'
import { usePlatformStore } from '@/stores/platform'

const route = useRoute()
const connection = useConnectionStore()
const settings = useSettingsStore()
const platform = usePlatformStore()

const pageName = () => {
  if (route.name === 'files') return settings.t('nav.files')
  if (route.name === 'settings') return settings.t('nav.settings')
  if (route.name === 'flash') return settings.t('flash.title')
  return settings.t('nav.home')
}

const statusLabel = () => {
  if (connection.isConnected) return settings.t('common.online')
  if (connection.status === 'connecting') return settings.t('common.connecting')
  return settings.t('common.offline')
}
</script>

<template>
  <header class="mobile-header">
    <RouterLink to="/" replace class="mobile-brand">
      <BrandMark :size="22" />
      <span class="mobile-brand__title">{{ pageName() }}</span>
    </RouterLink>

    <div class="mobile-header__actions">
      <RouterLink
        v-if="connection.isConnected"
        to="/terminal"
        class="status-chip"
        :title="settings.t('nav.terminal')"
      >
        <span class="status-dot status-dot--online" />
        <span>{{ statusLabel() }}</span>
        <ChevronRight :size="13" />
      </RouterLink>
      <span v-else class="status-chip">
        <span class="status-dot" />
        <span>{{ statusLabel() }}</span>
      </span>
      <button
        v-if="connection.isConnected"
        class="icon-btn icon-btn--bordered"
        :aria-label="settings.t('nav.terminal')"
        @click="$router.push('/terminal')"
      >
        <Terminal :size="15" />
      </button>
    </div>
    <span class="mobile-header__platform">{{ platform.osLabel }}</span>
  </header>
</template>

<style scoped>
.mobile-header {
  position: fixed;
  top: 0;
  left: 0;
  right: 0;
  z-index: 40;
  display: flex;
  align-items: center;
  gap: 10px;
  height: calc(var(--header-height) + env(safe-area-inset-top));
  padding: env(safe-area-inset-top) 14px 0;
  background: var(--bg-deep);
  border-bottom: 1px solid var(--border);
}

.mobile-brand {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
  color: var(--text);
}

.mobile-brand__title {
  font-size: 14px;
  font-weight: 600;
  letter-spacing: -0.01em;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.mobile-header__actions {
  display: flex;
  align-items: center;
  gap: 6px;
  margin-left: auto;
}

.status-chip {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 26px;
  padding: 0 8px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border);
  color: var(--muted);
  font-size: 12px;
  font-weight: 500;
}

.status-chip:hover {
  color: var(--text);
}

.mobile-header__platform {
  display: none;
}
</style>
