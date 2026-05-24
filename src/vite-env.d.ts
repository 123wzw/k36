/// <reference types="vite/client" />

declare module '*.vue' {
  import type { DefineComponent } from 'vue'
  const component: DefineComponent<{}, {}, any>
  export default component
}

declare module 'y-quill' {
  import * as Y from 'yjs'
  import Quill from 'quill'
  
  export class QuillBinding {
    constructor(ytext: Y.Text, quill: Quill)
    destroy(): void
  }
}
