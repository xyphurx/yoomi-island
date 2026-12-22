# Yoomi Island

一个轻量、可爱、随背景色自适应融合且**原生支持 AI / MCP 调用**的 Windows 桌面灵动岛工作台，基于 **Tauri 2 + React 19 + TypeScript** 构建。

## 核心特性

- **四边全圆角悬浮灵动胶囊**：100% 镜像对称悬浮胶囊，完美兼容 **MyDockFinder** 顶栏工作区（自动停靠于 `rcWork.top` 下方 `6px` 呼吸间距）；全屏观影或游戏时自动贴顶化为 `116 × 6` 柔光色带，悬停或收到 AI 提醒时灵动浮现。
- **YoomiPet 对称微交互**：双眼等宽等高（`14 × 20`）、微笑始终居中跟随；鼠标靠近灵动岛时柔和视线追踪与自然眨眼，悬停呈现爱心腮红，鼠标移开即平滑回正。
- **智能背景融合（Chameleon）**：通过 Win32 GDI 轻量采样胶囊周围背景色——白色底自动融合为通透**冰透蓝白**，绿色森林壁纸自动融合为**森雾青蓝**毛玻璃，其余色调谐波汇入冷青蓝；同时支持按时间 / 白天 / 黑夜切换。
- **双窗口按需省内存架构（v3）**：
  - **顶部常驻灵动岛（`main`, `600 × 340`）**：仅加载单层 GPU 圆角胶囊、小精灵与紧凑秒记视图，平时窗口外 100% 鼠标穿透、0% 空闲 CPU。
  - **独立按需工作台与设置（`workbench`, `980 × 660`）**：通过 `React.lazy` 代码分割独立打包，点击「打开工作台」或「设置」时按需创建，**点击关闭（`×`）即彻底销毁 WebView2 实例并释放内存**。
- **AI 原生接入 · MCP Server & CLI（v4）**：
  - 内置 `127.0.0.1` 本地安全桥接服务（随机 Bearer Token 写入 `%APPDATA%\xyz.umili.yoomi-island\bridge.json`，可在偏好设置随时一键开启/暂停）。
  - 随附零额外依赖的独立双模程序 **`yoomi-cli.exe`**：既可作为 **Antigravity / Claude Desktop / Cursor** 的标准 `stdio` MCP Server，也可在终端直接控制灵动岛提醒、读写灵感便签与切换主题。

## 目录结构

```text
yoomi-island/
├── AGENTS.md                        # AI Agent 与新模块扩展规范指南
├── src/
│   ├── components/
│   │   ├── island/                  # 常驻灵动胶囊、YoomiPet、偏好设置面板
│   │   └── workbench/               # 按需加载的独立工作台窗口 (React.lazy)
│   ├── lib/                         # Chameleon 智能融合算法、主题控制、Tauri IPC
│   ├── styles/                      # Warm Blue 主题变量、胶囊样式、独立工作台样式
│   ├── types/                       # WidgetModule 等模块化接口定义
│   └── widgets/
│       ├── registry.ts              # 模块化功能注册表
│       └── notes/                   # 随手记模块（紧凑秒记 + 懒加载 Markdown 分栏工作台）
└── src-tauri/
    └── src/
        ├── main.rs                  # 应用入口与窗口生命周期（workbench 关闭即销毁）
        ├── desktop.rs               # WorkArea 停靠、鼠标穿透、全屏检测、GDI 背景取色
        ├── workbench.rs             # 异步按需创建与路由注入独立工作台窗口
        ├── ai_bridge.rs             # 127.0.0.1 本地 AI 控制桥接与 Antigravity 一键配置
        ├── notes.rs / settings.rs   # 本地 Markdown 便签存储与跨窗口实时同步
        └── bin/yoomi-cli.rs         # 独立 MCP Server (stdio) + 命令行控制工具
```

## AI / MCP 与命令行用法

### 1. 一键接入 Antigravity / MCP 客户端
打开灵动岛右上角 **设置** -> **「AI 与 MCP 接入」**，点击 **「一键接入 Antigravity」** 即可自动写入 `~/.gemini/config/mcp_config.json`（或点击 **「复制 MCP 配置」** 粘贴至 Claude / Cursor）：

```json
{
  "mcpServers": {
    "yoomi-island": {
      "command": "C:\\path\\to\\yoomi-cli.exe",
      "args": ["mcp"]
    }
  }
}
```

开放的 MCP 工具：`yoomi_get_state`、`yoomi_notify`、`yoomi_island_control`、`yoomi_set_theme`、`yoomi_notes_list`、`yoomi_notes_save`、`yoomi_notes_delete`、`yoomi_get_schema`（以及 `yoomi://state`、`yoomi://notes`、`yoomi://schema` 资源）。

### 2. `yoomi-cli.exe` 命令行示例

```powershell
# 查看灵动岛运行状态与便签统计
yoomi-cli.exe status

# 让桌面顶部小精灵弹出灵动胶囊提醒（支持 happy / love / info 表情联动）
yoomi-cli.exe notify "编译通过，休息一下吧 ✨" --mood love

# 检索或新增本地 Markdown 灵感便签（与灵动岛/工作台实时同步）
yoomi-cli.exe notes list --pinned
yoomi-cli.exe notes add --title "架构灵感" --content "完成 MCP 本地桥接 #AI" --pin

# 控制灵动岛展开、打开独立工作台或切换主题
yoomi-cli.exe open notes
yoomi-cli.exe island expand
yoomi-cli.exe theme chameleon
```

## 开发与构建

环境要求：Node.js、Rust（`stable-x86_64-pc-windows-msvc`）、VS C++ Build Tools、WebView2 Runtime。

```powershell
# 安装前端依赖
npm.cmd install

# 浏览器预览调试（含森林绿/纯白底/深夜蓝背景测试与独立工作台窗口模拟）
npm.cmd run dev

# 类型检查并构建前端代码分割产物 (dist/)
npm.cmd run build

# 编译独立 Windows Release 双二进制 (yoomi-island.exe + yoomi-cli.exe)
cd src-tauri
cargo build --release --features custom-protocol --bins
```

编译产物位于：
- `src-tauri/target/release/yoomi-island.exe`（桌面灵动岛主程序）
- `src-tauri/target/release/yoomi-cli.exe`（MCP Server & CLI 工具）

## 本地数据位置

- 设置文件：`%APPDATA%\xyz.umili.yoomi-island\settings.json`
- AI 桥接令牌：`%APPDATA%\xyz.umili.yoomi-island\bridge.json`
- 便签目录：`<文档>\YoomiIsland\notes\`（纯 UTF-8 Markdown + YAML Frontmatter）
