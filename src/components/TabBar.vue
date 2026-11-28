<script setup lang="ts">
import { computed } from 'vue'
import { useRoute } from 'vue-router'
import { FolderOpen, Home, Settings } from 'lucide-vue-next'
import { useSettingsStore } from '@/stores/settings'

const route = useRoute()
const settings = useSettingsStore()

const items = computed(() => [
  { name: 'home', to: '/', label: settings.t('nav.home'), icon: Home },
  { name: 'files', to: '/files', label: settings.t('nav.files'), icon: FolderOpen },
  { name: 'settings', to: '/settings', label: settings.t('nav.settings'), icon: Settings },
])
</script>

<template>
  <nav class="tabbar" :aria-label="settings.t('nav.main')">
    <div class="tabbar__inner">
      <RouterLink
        v-for="item in items"
        :key="item.name"
        :to="item.to"
        replace
        class="tab"
        :class="{ 'tab--active': route.name === item.name }"
      >
        <component :is="item.icon" :size="19" :stroke-width="1.8" class="tab__icon" />
        <span class="tab__label">{{ item.label }}</span>
      </RouterLink>
    </div>
  </nav>
</template>

<style scoped>
.tabbar {
  position: fixed;
  left: 0;
  right: 0;
  bottom: 0;
  z-index: 50;
  background: var(--bg-deep);
  border-top: 1px solid var(--border);
  padding: 0 8px env(safe-area-inset-bottom);
}

.tabbar__inner {
  display: flex;
  align-items: stretch;
  height: var(--tabbar-height);
}

.tab {
  display: flex;
  flex: 1;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 3px;
  color: var(--faint);
  transition: color var(--transition);
  -webkit-tap-highlight-color: transparent;
}

.tab__icon {
  flex: none;
}

.tab__label {
  font-size: 10.5px;
  font-weight: 500;
  letter-spacing: 0.01em;
}

.tab--active {
  color: var(--accent);
}
</style>
