<template>
  <div class="note-editor">
    <div class="editor-main">
      <div class="editor-header">
        <input
          ref="titleInput"
          v-model="title"
          class="note-title-input"
          placeholder="无标题"
          @input="handleTitleChange"
          :disabled="isViewingHistory"
        />
        <button 
          class="time-machine-btn" 
          @click="toggleTimeMachine"
          :class="{ active: showTimeMachine }"
        >
          ⏰ 版本时光机
        </button>
      </div>
      
      <div class="editor-toolbar">
        <div class="sync-indicator">
          <span v-if="isSaving">💾 保存中...</span>
          <span v-else class="saved">✓ 已保存</span>
        </div>
        <div class="version-info">
          <template v-if="isViewingHistory">
            🔍 查看版本 {{ currentViewVersion }} / {{ maxVersion }}
          </template>
          <template v-else>
            当前版本: {{ version }}
          </template>
        </div>
      </div>

      <div 
        v-if="isViewingHistory" 
        class="history-view-banner"
      >
        <span>📜 正在浏览历史版本 (只读模式)</span>
        <div class="history-actions">
          <button class="restore-btn" @click="restoreCurrentVersion">
            ↩️ 恢复到此版本
          </button>
          <button class="close-history-btn" @click="exitHistoryView">
            ✕ 关闭
          </button>
        </div>
      </div>

      <div ref="editorContainer" class="editor-content"></div>
    </div>

    <transition name="slide">
      <div v-if="showTimeMachine" class="time-machine-panel">
        <div class="panel-header">
          <h3>⏰ 版本时光机</h3>
          <button class="close-btn" @click="toggleTimeMachine">✕</button>
        </div>

        <div class="version-slider-section">
          <label>拖动滑块查看历史版本</label>
          <input
            type="range"
            class="version-slider"
            :min="0"
            :max="maxVersion"
            :value="sliderVersion"
            @input="onSliderChange"
            :disabled="versions.length === 0"
          />
          <div class="slider-labels">
            <span>最早</span>
            <span class="current-version-badge" v-if="versions.length > 0">
              v{{ sliderVersion }}
            </span>
            <span>最新</span>
          </div>
        </div>

        <div class="version-info-card" v-if="currentVersionInfo">
          <div class="version-title">
            {{ currentVersionInfo.title || '无标题' }}
          </div>
          <div class="version-meta">
            <span class="version-tag">v{{ currentVersionInfo.version }}</span>
            <span class="version-time">{{ formatTime(currentVersionInfo.created_at) }}</span>
          </div>
          <div class="version-message">
            {{ currentVersionInfo.message }}
          </div>
        </div>

        <div class="versions-list">
          <h4>历史记录</h4>
          <div class="version-list-content">
            <div
              v-for="v in versions"
              :key="v.id"
              class="version-item"
              :class="{ active: isViewingHistory && currentViewVersion === v.version }"
              @click="viewVersion(v.version)"
            >
              <div class="version-item-header">
                <span class="version-num">v{{ v.version }}</span>
                <span class="version-item-time">{{ formatTime(v.created_at) }}</span>
              </div>
              <div class="version-item-message">{{ v.message }}</div>
              <div class="version-item-title">{{ v.title || '无标题' }}</div>
            </div>
            <div v-if="versions.length === 0" class="empty-versions">
              暂无历史版本
            </div>
          </div>
        </div>
      </div>
    </transition>
  </div>
</template>

<script setup lang="ts">
import { ref, onMounted, onUnmounted, watch, computed } from 'vue'
import { useRoute } from 'vue-router'
import { invoke } from '@tauri-apps/api'
import { emit, listen } from '@tauri-apps/api/event'
import * as Y from 'yjs'
import { QuillBinding } from 'y-quill'
import Quill from 'quill'
import 'quill/dist/quill.snow.css'

interface VersionInfo {
  id: string
  note_id: string
  version: number
  title: string
  created_at: string
  message: string
}

const route = useRoute()
const editorContainer = ref<HTMLElement | null>(null)
const titleInput = ref<HTMLInputElement | null>(null)

const title = ref('')
const isSaving = ref(false)
const version = ref(0)
const versions = ref<VersionInfo[]>([])
const showTimeMachine = ref(false)
const isViewingHistory = ref(false)
const currentViewVersion = ref(0)
const sliderVersion = ref(0)

let ydoc: Y.Doc | null = null
let ytext: Y.Text | null = null
let quill: Quill | null = null
let binding: QuillBinding | null = null
let saveTimeout: number | null = null
let originalContent: Uint8Array | null = null
let originalTitle = ''

const maxVersion = computed(() => {
  return versions.value.length > 0 ? versions.value[0].version : 0
})

const currentVersionInfo = computed(() => {
  if (isViewingHistory.value) {
    return versions.value.find(v => v.version === currentViewVersion.value)
  }
  return versions.value[0]
})

const initEditor = () => {
  if (!editorContainer.value) return
  
  ydoc = new Y.Doc()
  ytext = ydoc.getText('quill')
  
  quill = new Quill(editorContainer.value, {
    theme: 'snow',
    placeholder: '开始写作...',
    readOnly: false,
    modules: {
      toolbar: [
        [{ 'header': [1, 2, 3, false] }],
        ['bold', 'italic', 'underline', 'strike'],
        [{ 'list': 'ordered'}, { 'list': 'bullet' }],
        [{ 'color': [] }, { 'background': [] }],
        ['link', 'code-block'],
        ['clean']
      ]
    }
  })
  
  const style = document.createElement('style')
  style.textContent = `
    .ql-container {
      font-size: 16px;
      color: var(--text-primary);
      background: var(--bg-primary);
      border: none;
    }
    .ql-editor {
      min-height: 300px;
      padding: 20px;
    }
    .ql-editor.ql-blank::before {
      color: var(--text-secondary);
    }
    .ql-toolbar {
      background: var(--bg-secondary);
      border-color: var(--border);
    }
    .ql-toolbar button {
      color: var(--text-secondary);
    }
    .ql-toolbar button:hover {
      color: var(--accent);
    }
    .ql-toolbar .ql-stroke {
      stroke: var(--text-secondary);
    }
    .ql-toolbar .ql-fill {
      fill: var(--text-secondary);
    }
    .ql-snow .ql-picker {
      color: var(--text-secondary);
    }
  `
  document.head.appendChild(style)
  
  binding = new QuillBinding(ytext, quill)
  
  ydoc.on('update', () => {
    if (isViewingHistory.value) return
    isSaving.value = true
    if (saveTimeout) clearTimeout(saveTimeout)
    saveTimeout = window.setTimeout(saveNote, 1000)
  })
}

const loadNote = async (id: string) => {
  try {
    const note = await invoke('get_note', { id }) as {
      id: string
      title: string
      content: string
      version: number
    }
    
    title.value = note.title
    version.value = note.version
    
    if (note.content && ydoc) {
      const update = new Uint8Array(Buffer.from(note.content, 'base64'))
      Y.applyUpdate(ydoc, update)
    }

    await loadVersions(id)
  } catch (e) {
    console.error('加载笔记失败:', e)
  }
}

const loadVersions = async (noteId: string) => {
  try {
    versions.value = await invoke('get_note_versions', { noteId }) as VersionInfo[]
    if (versions.value.length > 0) {
      sliderVersion.value = versions.value[0].version
    }
  } catch (e) {
    console.error('加载版本列表失败:', e)
  }
}

const saveNote = async () => {
  const id = route.params.id as string
  if (!id || id === 'new' || !ydoc || isViewingHistory.value) return
  
  try {
    const update = Y.encodeStateAsUpdate(ydoc)
    const content = Buffer.from(update).toString('base64')
    
    await invoke('update_note', {
      id,
      title: title.value,
      content
    })
    
    version.value++
    isSaving.value = false
    emit('notes-updated')
    
    await loadVersions(id)
  } catch (e) {
    console.error('保存笔记失败:', e)
    isSaving.value = false
  }
}

const handleTitleChange = () => {
  if (isViewingHistory.value) return
  isSaving.value = true
  if (saveTimeout) clearTimeout(saveTimeout)
  saveTimeout = window.setTimeout(saveNote, 500)
}

const toggleTimeMachine = () => {
  showTimeMachine.value = !showTimeMachine.value
  if (!showTimeMachine.value && isViewingHistory.value) {
    exitHistoryView()
  }
}

const onSliderChange = (event: Event) => {
  const target = event.target as HTMLInputElement
  const ver = parseInt(target.value)
  sliderVersion.value = ver
  viewVersion(ver)
}

const viewVersion = async (ver: number) => {
  const noteId = route.params.id as string
  if (!noteId || !ydoc) return

  if (!isViewingHistory.value) {
    originalContent = Y.encodeStateAsUpdate(ydoc)
    originalTitle = title.value
  }

  try {
    const snapshot = await invoke('get_note_version_snapshot', {
      noteId,
      version: ver
    }) as {
      content: string
      snapshot: string
      title: string
      version: number
    }

    isViewingHistory.value = true
    currentViewVersion.value = ver
    sliderVersion.value = ver
    
    title.value = snapshot.title

    if (quill) {
      quill.enable(false)
    }

    const tempDoc = new Y.Doc()
    const tempText = tempDoc.getText('quill')
    
    if (snapshot.snapshot) {
      const update = new Uint8Array(Buffer.from(snapshot.snapshot, 'base64'))
      Y.applyUpdate(tempDoc, update)
    }

    if (binding) {
      binding.destroy()
    }

    ydoc.destroy()
    ydoc = tempDoc
    ytext = ydoc.getText('quill')
    
    binding = new QuillBinding(ytext, quill!)
    
    ydoc.on('update', () => {
      if (isViewingHistory.value) return
      isSaving.value = true
      if (saveTimeout) clearTimeout(saveTimeout)
      saveTimeout = window.setTimeout(saveNote, 1000)
    })
  } catch (e) {
    console.error('查看历史版本失败:', e)
  }
}

const exitHistoryView = () => {
  if (!ydoc || !quill || !originalContent) {
    isViewingHistory.value = false
    return
  }

  const tempDoc = new Y.Doc()
  Y.applyUpdate(tempDoc, originalContent)

  if (binding) {
    binding.destroy()
  }

  ydoc.destroy()
  ydoc = tempDoc
  ytext = ydoc.getText('quill')
  
  binding = new QuillBinding(ytext, quill)
  
  quill.enable(true)
  title.value = originalTitle
  isViewingHistory.value = false
  currentViewVersion.value = 0

  ydoc.on('update', () => {
    if (isViewingHistory.value) return
    isSaving.value = true
    if (saveTimeout) clearTimeout(saveTimeout)
    saveTimeout = window.setTimeout(saveNote, 1000)
  })
}

const restoreCurrentVersion = async () => {
  const noteId = route.params.id as string
  if (!noteId || !isViewingHistory.value) return

  if (!confirm(`确定要恢复到版本 ${currentViewVersion.value} 吗？`)) {
    return
  }

  try {
    await invoke('restore_note_version', {
      noteId,
      version: currentViewVersion.value
    })

    originalContent = null
    originalTitle = ''
    
    exitHistoryView()
    await loadNote(noteId)
    
    emit('notes-updated')
  } catch (e) {
    console.error('恢复版本失败:', e)
  }
}

const formatTime = (timeStr: string) => {
  const date = new Date(timeStr)
  const now = new Date()
  const diff = now.getTime() - date.getTime()
  
  if (diff < 60000) return '刚刚'
  if (diff < 3600000) return `${Math.floor(diff / 60000)}分钟前`
  if (diff < 86400000) return `${Math.floor(diff / 3600000)}小时前`
  if (diff < 604800000) return `${Math.floor(diff / 86400000)}天前`
  
  return date.toLocaleString('zh-CN', {
    month: '2-digit',
    day: '2-digit',
    hour: '2-digit',
    minute: '2-digit'
  })
}

watch(() => route.params.id, async (newId) => {
  if (newId && newId !== 'new') {
    isViewingHistory.value = false
    showTimeMachine.value = false
    originalContent = null
    originalTitle = ''
    
    if (ydoc) {
      ydoc.destroy()
    }
    initEditor()
    await loadNote(newId as string)
  }
})

onMounted(async () => {
  initEditor()
  
  if (route.params.id && route.params.id !== 'new') {
    await loadNote(route.params.id as string)
  }
  
  await listen('sync-note', async (event: any) => {
    const { id, update: updateBase64 } = event.payload
    if (id === route.params.id && ydoc && !isViewingHistory.value) {
      const update = new Uint8Array(Buffer.from(updateBase64, 'base64'))
      Y.applyUpdate(ydoc, update)
    }
  })
})

onUnmounted(() => {
  if (saveTimeout) clearTimeout(saveTimeout)
  if (ydoc) ydoc.destroy()
  if (binding) binding.destroy()
})
</script>

<style scoped>
.note-editor {
  flex: 1;
  display: flex;
  background: var(--bg-primary);
  overflow: hidden;
}

.editor-main {
  flex: 1;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.editor-header {
  padding: 20px 32px 12px;
  border-bottom: 1px solid var(--border);
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
}

.note-title-input {
  flex: 1;
  font-size: 28px;
  font-weight: 600;
  color: var(--text-primary);
  background: transparent;
  border: none;
  outline: none;
}

.note-title-input:disabled {
  opacity: 0.7;
}

.note-title-input::placeholder {
  color: var(--text-secondary);
}

.time-machine-btn {
  padding: 8px 16px;
  background: var(--bg-tertiary);
  color: var(--text-primary);
  border: 1px solid var(--border);
  border-radius: 8px;
  font-size: 13px;
  transition: all 0.2s;
  white-space: nowrap;
}

.time-machine-btn:hover {
  background: var(--accent);
  border-color: var(--accent);
}

.time-machine-btn.active {
  background: var(--accent);
  border-color: var(--accent);
}

.editor-toolbar {
  display: flex;
  justify-content: space-between;
  align-items: center;
  padding: 8px 32px;
  background: var(--bg-secondary);
  border-bottom: 1px solid var(--border);
}

.sync-indicator {
  font-size: 13px;
  color: var(--text-secondary);
}

.sync-indicator .saved {
  color: var(--success);
}

.version-info {
  font-size: 12px;
  color: var(--text-secondary);
}

.history-view-banner {
  display: flex;
  justify-content: space-between;
  align-items: center;
  padding: 10px 32px;
  background: linear-gradient(135deg, var(--accent), #ff6b6b);
  color: white;
  font-size: 13px;
}

.history-actions {
  display: flex;
  gap: 10px;
}

.restore-btn,
.close-history-btn {
  padding: 6px 12px;
  border-radius: 6px;
  font-size: 12px;
  transition: all 0.2s;
}

.restore-btn {
  background: rgba(255, 255, 255, 0.2);
  color: white;
  border: 1px solid rgba(255, 255, 255, 0.3);
}

.restore-btn:hover {
  background: rgba(255, 255, 255, 0.3);
}

.close-history-btn {
  background: transparent;
  color: white;
  border: 1px solid rgba(255, 255, 255, 0.3);
}

.close-history-btn:hover {
  background: rgba(255, 255, 255, 0.15);
}

.editor-content {
  flex: 1;
  overflow-y: auto;
}

.editor-content :deep(.ql-container) {
  height: 100%;
}

.time-machine-panel {
  width: 360px;
  background: var(--bg-secondary);
  border-left: 1px solid var(--border);
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.slide-enter-active,
.slide-leave-active {
  transition: all 0.3s ease;
}

.slide-enter-from,
.slide-leave-to {
  width: 0;
  opacity: 0;
  overflow: hidden;
}

.panel-header {
  display: flex;
  justify-content: space-between;
  align-items: center;
  padding: 16px 20px;
  border-bottom: 1px solid var(--border);
}

.panel-header h3 {
  font-size: 16px;
  font-weight: 600;
  color: var(--text-primary);
}

.close-btn {
  width: 28px;
  height: 28px;
  background: transparent;
  color: var(--text-secondary);
  border: none;
  border-radius: 6px;
  font-size: 16px;
  cursor: pointer;
  display: flex;
  align-items: center;
  justify-content: center;
}

.close-btn:hover {
  background: var(--bg-tertiary);
  color: var(--text-primary);
}

.version-slider-section {
  padding: 20px;
  border-bottom: 1px solid var(--border);
}

.version-slider-section label {
  display: block;
  font-size: 13px;
  color: var(--text-secondary);
  margin-bottom: 12px;
}

.version-slider {
  width: 100%;
  height: 6px;
  -webkit-appearance: none;
  appearance: none;
  background: var(--bg-tertiary);
  border-radius: 3px;
  outline: none;
}

.version-slider::-webkit-slider-thumb {
  -webkit-appearance: none;
  appearance: none;
  width: 18px;
  height: 18px;
  background: var(--accent);
  border-radius: 50%;
  cursor: pointer;
  transition: all 0.2s;
  box-shadow: 0 2px 8px rgba(233, 69, 96, 0.4);
}

.version-slider::-webkit-slider-thumb:hover {
  transform: scale(1.1);
}

.version-slider:disabled {
  opacity: 0.5;
}

.slider-labels {
  display: flex;
  justify-content: space-between;
  align-items: center;
  margin-top: 8px;
  font-size: 11px;
  color: var(--text-secondary);
}

.current-version-badge {
  background: var(--accent);
  color: white;
  padding: 2px 8px;
  border-radius: 10px;
  font-weight: 500;
}

.version-info-card {
  padding: 16px 20px;
  background: var(--bg-tertiary);
  margin: 12px;
  border-radius: 10px;
  border: 1px solid var(--border);
}

.version-title {
  font-size: 15px;
  font-weight: 600;
  color: var(--text-primary);
  margin-bottom: 8px;
}

.version-meta {
  display: flex;
  gap: 10px;
  margin-bottom: 8px;
}

.version-tag {
  background: var(--accent);
  color: white;
  padding: 2px 8px;
  border-radius: 10px;
  font-size: 11px;
  font-weight: 600;
}

.version-time {
  font-size: 12px;
  color: var(--text-secondary);
  align-self: center;
}

.version-message {
  font-size: 13px;
  color: var(--text-secondary);
}

.versions-list {
  flex: 1;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.versions-list h4 {
  padding: 12px 20px 8px;
  font-size: 13px;
  font-weight: 600;
  color: var(--text-secondary);
  text-transform: uppercase;
  letter-spacing: 0.5px;
}

.version-list-content {
  flex: 1;
  overflow-y: auto;
  padding: 0 12px 12px;
}

.version-item {
  padding: 12px;
  border-radius: 8px;
  cursor: pointer;
  margin-bottom: 6px;
  transition: all 0.2s;
  border: 1px solid transparent;
}

.version-item:hover {
  background: var(--bg-tertiary);
}

.version-item.active {
  background: var(--bg-tertiary);
  border-color: var(--accent);
}

.version-item-header {
  display: flex;
  justify-content: space-between;
  align-items: center;
  margin-bottom: 4px;
}

.version-num {
  font-size: 13px;
  font-weight: 600;
  color: var(--text-primary);
}

.version-item-time {
  font-size: 11px;
  color: var(--text-secondary);
}

.version-item-message {
  font-size: 12px;
  color: var(--accent);
  margin-bottom: 2px;
}

.version-item-title {
  font-size: 12px;
  color: var(--text-secondary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.empty-versions {
  text-align: center;
  padding: 40px 20px;
  color: var(--text-secondary);
  font-size: 13px;
}
</style>
