# Yoomi Island

一个轻量、可爱、可随背景色自适应融合的 Windows 桌面灵动岛工作台，基于 **Tauri 2 + React 19 + TypeScript** 构建。

## 特性

- **悬浮灵动胶囊**：四边全圆角对称胶囊，适配 MyDockFinder 顶栏工作区（自动停靠在 `rcWork.top` 下方），全屏应用时自动缩成屏幕顶边柔光色带，鼠标靠近即弹性回弹。
- **YoomiPet 微交互**：双眼等宽等高、居中微笑，靠近灵动岛时平滑视线追踪并自然眨眼，悬停呈现爱心与腮红表情，远离时自动回正对称。
- **智能背景融合（Chameleon）**：通过 Win32 GDI 轻量采样灵动岛周围屏幕背景色，白色背景融合成通透蓝白，绿色背景融合成青蓝毛玻璃；同时支持按时间（07:00–19:00）/ 白天 / 黑夜手动切换。
- **超轻量常驻**：GPU 硬件圆角模糊层、精准窗口外鼠标穿透、近距离限流鼠标 IPC、系统托盘与开机自启动。
- **可扩展模块架构**：内置首期模块「随手记 / 灵感便签」（紧凑态秒记 + 置顶预览 + 一键复制，完整工作台支持 Markdown 实时分栏预览与本地 `.md` 存储）。后续新增模块只需放在 `src/widgets/<name>/` 并在 `src/widgets/registry.ts` 注册即可。

## 目录结构

```text
yoomi-island/
├── src/
│   ├── components/island/   # 灵动岛外壳、小精灵、设置面板
│   ├── lib/                 # 主题、智能融合取色、Tauri IPC 桥接
│   ├── styles/              # 全局样式与 Warm Blue 主题变量
│   ├── types/               # WidgetModule 等共享类型
│   └── widgets/
│       ├── registry.ts      # 模块注册表
│       └── notes/           # 随手记 / 灵感便签模块
└── src-tauri/
    ├── icons/               # 应用与托盘图标
    └── src/                 # 桌面停靠、鼠标穿透、全屏检测、取色、托盘、本地便签
```

## 开发与构建

环境要求：Node.js、Rust（`stable-x86_64-pc-windows-msvc`）、VS C++ Build Tools、WebView2 Runtime。

```powershell
# 安装前端依赖
npm.cmd install

# 浏览器预览调试（含模拟全屏与背景色切换工具条）
npm.cmd run dev

# 构建前端静态资源
npm.cmd run build

# 编译独立 Windows Release 可执行文件
cd src-tauri
cargo build --release --features custom-protocol
```

编译产物位于 `src-tauri/target/release/yoomi-island.exe`。

## 本地数据位置

- 设置文件：`%APPDATA%\xyz.umili.yoomi-island\settings.json`
- 便签目录：`<文档>\YoomiIsland\notes\`（纯 UTF-8 Markdown + YAML Frontmatter）
