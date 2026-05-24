<template>
  <aside class="sidebar">
    <div class="sidebar-header">
      <button class="new-note-btn" @click="createNewNote">
        <span>+</span> 新建笔记
      </button>
    </div>
    <div class="notes-list">
      <div
        v-for="note in notes"
        :key="note.id"
        class="note-item"
        :class="{ active: currentNoteId === note.id }"
        @click="selectNote(note.id)"
      >
        <div class="note-title">{{ note.title || '无标题' }}</div>
        <div class="note-meta">
          <span class="note-date">{{ formatDate(note.updated_at) }}</span>
          <button class="delete-btn" @click.stop="deleteNote(note.id)">×</button>
        </div>
      </div>
      <div v-if="notes.length === 0" class="empty-state">
        <p>还没有笔记</p>
        <p class="hint">点击上方按钮创建</p>
      </div>
    </div>
  </aside>
</template>

<script setup lang="ts">
import { ref, onMounted, watch } from 'vue'
import { useRouter, useRoute } from 'vue-router'
import { invoke } from '@tauri-apps/api'
import { emit, listen } from '@tauri-apps/api/event'

interface Note {
  id: string
  title: string
  created_at: string
  updated_at: string
}

const notes = ref<Note[]>([])
const router = useRouter()
const route = useRoute()

const currentNoteId = ref<string | null>(null)

const loadNotes = async () => {
  try {
    notes.value = await invoke('list_notes')
  } catch (e) {
    console.error('加载笔记失败:', e)
  }
}

const createNewNote = async () => {
  try {
    const id = await invoke('create_note')
    emit('note-created', { id })
    router.push(`/note/${id}`)
  } catch (e) {
    console.error('创建笔记失败:', e)
  }
}

const selectNote = (id: string) => {
  router.push(`/note/${id}`)
}

const deleteNote = async (id: string) => {
  if (confirm('确定要删除这篇笔记吗？')) {
    try {
      await invoke('delete_note', { id })
      if (currentNoteId.value === id) {
        if (notes.value.length > 1) {
          const otherNote = notes.value.find(n => n.id !== id)
          if (otherNote) {
            router.push(`/note/${otherNote.id}`)
          }
        } else {
          createNewNote()
        }
      }
      await loadNotes()
    } catch (e) {
      console.error('删除笔记失败:', e)
    }
  }
}

const formatDate = (dateStr: string) => {
  const date = new Date(dateStr)
  const now = new Date()
  const diff = now.getTime() - date.getTime()
  
  if (diff < 60000) return '刚刚'
  if (diff < 3600000) return `${Math.floor(diff / 60000)}分钟前`
  if (diff < 86400000) return `${Math.floor(diff / 3600000)}小时前`
  if (diff < 604800000) return `${Math.floor(diff / 86400000)}天前`
  
  return date.toLocaleDateString('zh-CN')
}

watch(() => route.params.id, (id) => {
  currentNoteId.value = id as string || null
}, { immediate: true })

onMounted(async () => {
  await loadNotes()
  
  await listen('notes-updated', () => {
    loadNotes()
  })
})
</script>

<style scoped>
.sidebar {
  width: 280px;
  background: var(--bg-secondary);
  border-right: 1px solid var(--border);
  display: flex;
  flex-direction: column;
  height: 100%;
}

.sidebar-header {
  padding: 16px;
  border-bottom: 1px solid var(--border);
}

.new-note-btn {
  width: 100%;
  padding: 12px 16px;
  background: var(--accent);
  color: white;
  border-radius: 8px;
  font-size: 14px;
  font-weight: 500;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 8px;
  transition: all 0.2s;
}

.new-note-btn:hover {
  background: var(--accent-hover);
  transform: translateY(-1px);
}

.new-note-btn span {
  font-size: 18px;
}

.notes-list {
  flex: 1;
  overflow-y: auto;
  padding: 8px;
}

.note-item {
  padding: 12px;
  border-radius: 8px;
  cursor: pointer;
  margin-bottom: 4px;
  transition: all 0.2s;
}

.note-item:hover {
  background: var(--bg-tertiary);
}

.note-item.active {
  background: var(--bg-tertiary);
  border-left: 3px solid var(--accent);
}

.note-title {
  font-size: 14px;
  font-weight: 500;
  color: var(--text-primary);
  margin-bottom: 6px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.note-meta {
  display: flex;
  justify-content: space-between;
  align-items: center;
}

.note-date {
  font-size: 12px;
  color: var(--text-secondary);
}

.delete-btn {
  width: 20px;
  height: 20px;
  background: transparent;
  color: var(--text-secondary);
  border-radius: 4px;
  font-size: 16px;
  display: flex;
  align-items: center;
  justify-content: center;
  opacity: 0;
  transition: all 0.2s;
}

.note-item:hover .delete-btn {
  opacity: 1;
}

.delete-btn:hover {
  background: var(--accent);
  color: white;
}

.empty-state {
  text-align: center;
  padding: 40px 20px;
  color: var(--text-secondary);
}

.empty-state p {
  margin-bottom: 8px;
}

.empty-state .hint {
  font-size: 12px;
  opacity: 0.7;
}
</style>
