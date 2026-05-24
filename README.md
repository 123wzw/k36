# P2P Notes - 去中心化协同笔记应用

一个基于 Tauri + Vue 构建的桌面端笔记应用，支持离线编辑和局域网 P2P 同步。

## 技术架构

### 前端
- **Vue 3** - 渐进式 JavaScript 框架
- **TypeScript** - 类型安全
- **Quill** - 富文本编辑器
- **Yjs** - CRDT 库（前端协同编辑）
- **Vite** - 构建工具

### 后端 (Rust)
- **Tauri** - 桌面应用框架
- **SQLite** - 本地数据存储
- **Yrs** - Yjs 的 Rust 实现（CRDT 数据结构）
- **Libp2p** - P2P 网络协议栈
  - mDNS - 局域网设备发现
  - Gossipsub - 消息广播
  - Kademlia - DHT 路由
  - TCP + Yamux + Noise - 传输层

## 功能特性

- ✅ 本地笔记存储 (SQLite)
- ✅ 富文本编辑器 (Quill)
- ✅ CRDT 数据结构支持离线编辑 (Yrs)
- ✅ 局域网设备发现 (mDNS)
- ✅ P2P 数据同步 (Gossipsub)
- ✅ 无需中心服务器
- ✅ 自动版本合并

## 项目结构

```
k36/
├── src/                          # 前端 Vue 代码
│   ├── components/
│   │   ├── Header.vue           # 顶部导航栏
│   │   └── Sidebar.vue          # 侧边栏笔记列表
│   ├── views/
│   │   └── NoteEditor.vue       # 笔记编辑器
│   ├── router/
│   │   └── index.ts             # 路由配置
│   ├── App.vue                  # 根组件
│   ├── main.ts                  # 入口文件
│   └── style.css                # 全局样式
├── src-tauri/                    # 后端 Rust 代码
│   ├── src/
│   │   ├── main.rs              # 主入口 + Tauri 命令
│   │   ├── db.rs                # SQLite 数据库模块
│   │   ├── crdt.rs              # Yrs CRDT 模块
│   │   └── p2p.rs               # Libp2p 网络模块
│   ├── Cargo.toml               # Rust 依赖
│   └── tauri.conf.json          # Tauri 配置
├── package.json                 # npm 依赖
├── vite.config.ts               # Vite 配置
└── tsconfig.json                # TypeScript 配置
```

## 快速开始

### 环境要求

- Node.js >= 18
- Rust >= 1.70
- Windows 10/11 (支持 WebView2)

### 安装依赖

```bash
npm install
```

### 开发模式

```bash
npm run tauri dev
```

### 构建生产版本

```bash
npm run tauri build
```

## 核心模块说明

### 数据库模块 (db.rs)

- `create_note()` - 创建新笔记
- `get_note(id)` - 获取笔记内容
- `update_note(id, title, content)` - 更新笔记
- `delete_note(id)` - 删除笔记
- `list_notes()` - 列出所有笔记
- `merge_note_from_peer()` - 合并来自对等节点的笔记

### CRDT 模块 (crdt.rs)

- `CrdtManager` - CRDT 文档管理器
- `encode_state_as_update()` - 编码文档状态
- `apply_update()` - 应用更新
- `merge_updates()` - 合并多个更新

### P2P 网络模块 (p2p.rs)

- mDNS 局域网设备发现
- Gossipsub 消息广播
- 支持三种消息类型：
  - `NoteUpdate` - 笔记更新广播
  - `FullSyncRequest` - 全量同步请求
  - `FullSyncResponse` - 全量同步响应

## 工作原理

### 离线编辑

1. 用户在前端编辑笔记
2. Yjs 记录所有操作作为 CRDT 更新
3. 自动保存到本地 SQLite 数据库
4. 版本号自动递增

### P2P 同步

1. 应用启动时通过 mDNS 发现局域网内其他设备
2. 建立连接后自动请求全量同步
3. 笔记更新时通过 Gossipsub 广播到所有节点
4. 接收节点根据版本号决定是否合并
5. CRDT 自动处理并发编辑冲突

## 数据格式

### 笔记数据结构

| 字段 | 类型 | 说明 |
|------|------|------|
| id | String | UUID |
| title | String | 笔记标题 |
| content | BLOB | Yjs CRDT 编码二进制 |
| version | Integer | 版本号（用于冲突解决） |
| created_at | DateTime | 创建时间 |
| updated_at | DateTime | 更新时间 |

## 开发说明

### 添加 Tauri 命令

在 `src-tauri/src/main.rs` 中添加 `#[tauri::command]` 宏标记的函数，然后在 `invoke_handler!` 中注册。

### 前端调用后端

```typescript
import { invoke } from '@tauri-apps/api'

const result = await invoke('command_name', { param1: value1 })
```

### 事件通信

后端发送事件：
```rust
app_handle.emit_all("event-name", payload)?;
```

前端监听事件：
```typescript
import { listen } from '@tauri-apps/api/event'

await listen('event-name', (event) => {
  console.log(event.payload)
})
```

## 已知问题

1. 初次编译需要下载大量 Rust 依赖，可能需要较长时间
2. 图标文件需要使用 `tauri icon` 命令生成
3. Windows 防火墙可能会提示允许网络访问

## 未来改进

- [ ] 支持端到端加密
- [ ] 支持大文件附件
- [ ] 历史版本浏览和回滚
- [ ] 笔记标签和分类
- [ ] 搜索功能
- [ ] 主题切换

## License

MIT
