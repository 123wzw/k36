import { createRouter, createWebHashHistory } from 'vue-router'
import NoteEditor from '../views/NoteEditor.vue'

const routes = [
  {
    path: '/',
    redirect: '/note/new'
  },
  {
    path: '/note/:id',
    name: 'NoteEditor',
    component: NoteEditor
  }
]

const router = createRouter({
  history: createWebHashHistory(),
  routes
})

export default router
