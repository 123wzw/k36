<template>
  <header class="header">
    <div class="header-left">
      <h1 class="app-title">📝 P2P Notes</h1>
    </div>
    <div class="header-right">
      <div class="sync-status" :class="syncStatus">
        <span class="status-dot"></span>
        <span class="status-text">{{ statusText }}</span>
      </div>
      <div class="peer-count">
        <span>🔗 {{ peerCount }} 设备在线</span>
      </div>
    </div>
  </header>
</template>

<script setup lang="ts">
import { ref, onMounted, onUnmounted } from 'vue'
import { invoke } from '@tauri-apps/api'

const syncStatus = ref<'connected' | 'disconnected' | 'syncing'>('disconnected')
const peerCount = ref(0)

const statusText = {
  connected: '已连接',
  disconnected: '离线',
  syncing: '同步中'
}

let statusInterval: number | null = null

const updateStatus = async () => {
  try {
    const status: { connected: boolean; peer_count: number } = await invoke('get_network_status')
    syncStatus.value = status.connected ? 'connected' : 'disconnected'
    peerCount.value = status.peer_count
  } catch (e) {
    syncStatus.value = 'disconnected'
    peerCount.value = 0
  }
}

onMounted(() => {
  updateStatus()
  statusInterval = window.setInterval(updateStatus, 3000)
})

onUnmounted(() => {
  if (statusInterval) {
    clearInterval(statusInterval)
  }
})
</script>

<style scoped>
.header {
  display: flex;
  justify-content: space-between;
  align-items: center;
  padding: 12px 20px;
  background: var(--bg-secondary);
  border-bottom: 1px solid var(--border);
}

.header-left {
  display: flex;
  align-items: center;
  gap: 12px;
}

.app-title {
  font-size: 18px;
  font-weight: 600;
  color: var(--text-primary);
}

.header-right {
  display: flex;
  align-items: center;
  gap: 20px;
}

.sync-status {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 6px 12px;
  border-radius: 20px;
  background: var(--bg-tertiary);
  font-size: 13px;
}

.status-dot {
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: var(--text-secondary);
}

.sync-status.connected .status-dot {
  background: var(--success);
  box-shadow: 0 0 8px var(--success);
}

.sync-status.syncing .status-dot {
  background: var(--warning);
  animation: pulse 1s infinite;
}

@keyframes pulse {
  0%, 100% { opacity: 1; }
  50% { opacity: 0.5; }
}

.status-text {
  color: var(--text-secondary);
}

.sync-status.connected .status-text {
  color: var(--success);
}

.peer-count {
  font-size: 13px;
  color: var(--text-secondary);
}
</style>
