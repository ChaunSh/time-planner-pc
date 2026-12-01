# HKUST Scheduler

面向 Windows 桌面的本地优先学术日程与任务管理应用，基于 **Tauri 2 + React 19 + TypeScript + Rust (SQLite) + .NET 10** 构建，遵循 Material 3 Expressive 设计规范。

---

## 一、使用说明

### 1. 学期与课程管理
- **学期**：在「学期」页创建、编辑、切换或归档学期；支持管理节假日、调课日与考试周等学术日期，并支持在 Windows 端上传学术日历 PDF 由 AI 辅助提取后逐条审核导入。
- **课程**：在「课程」页支持直接粘贴 **SIS 课表文本**预览并批量导入，也支持手动添加/编辑课程、课程颜色、教学周规则（全周/单周/双周/自定义周）以及单次停课/调课/补课例外。

### 2. 日历视图
- 提供 **日 / 周 / 月 / 事件** 四种视图，支持在「设置 → 常规」中自定义日/周视图的起止时间范围。
- 顶部自动展示接下来最近的一场未完成日程；鼠标悬停日程卡片可查看详情，若来源于 Canvas 且包含链接，可在悬浮窗中直接点击「打开 Canvas」跳转。

### 3. To Do（待办与 Canvas 任务）
- 统一管理个人新建待办与 Canvas 任务（支持在「设置 → Canvas」配置私人 Canvas Calendar Feed 自动同步，或手动导入 `.ics` 文件）。
- 支持为每个待办设置**真实 DDL** 与**规划时间**，并支持按真实 DDL 或规划时间排序。
- 汇总区分为 **待处理**、**已错过**、**已完成** 三类；支持过期 Canvas 任务自动标记完成，支持将误识别或不需要的任务移入「已移除」分类并随时撤回恢复。
- 带有 Canvas `.ics` 链接的任务可直接点击「打开 Canvas」在系统浏览器打开。

### 4. 桌面小组件
- 点击左侧栏底部圆形小组件图标（左键显示/隐藏，显示时右键切换鼠标穿透），或在「设置 → 桌面小组件」中控制显隐。
- **顶栏快捷操作**：
  - **层级切换**（首个按钮，点击三态轮换）：**桌面**（与桌面同级、支持 `Win+D` 显示桌面）→ **普通**（正常窗口）→ **顶层**（总在顶层）。
  - **锁定位置 / 紧凑视图 / 全屏自动隐藏 / 定位到桌面四角**（自动适配多显示器、混合 DPI 并避开任务栏保留边距）。
- 紧凑视图仅展示接下来最近的日程；完整视图同时展示日程与 To Do。小组件的 To Do 展示模式（自动未来 N 天 / 手动 / 结合）、手动固定项以及内容同步开关均在「设置 → 桌面小组件」统一配置。

### 5. 邮件解析与 AI 审核
- 打开应用时会自动在后台启动本地邮件服务（`CoursePlanner.MailService.exe`），可在「设置 → 邮件服务」登录 Microsoft 365 账户并管理缓存与同步间隔，在「设置 → AI 配置」配置兼容接口的模型参数。
- 在「邮件解析」页支持查看缓存邮件、一键跳转 **Outlook 网页**定位对应邮件、单封或一键批量 AI 分析（相同正文/PDF 自动复用本地缓存，避免重复消耗用量），提取出的活动经人工确认后写入本地日历。

### 6. 外观与系统设置
- **设置 → 常规**：切换浅色 / 深色 / 跟随系统、选择 8 套 M3E 主题色（实时同步至主窗口与桌面小组件）、切换中/英文界面、配置日历时间范围以及 **Windows 开机自启动**。
- **设置 → 局域网同步**：可作为 Windows 权威端与局域网内的移动端同步课表与日程数据。

---

## 二、编译与打包方法（Windows）

### 1. 环境依赖
- **Node.js**（含 `npm`）
- **Rust 工具链**（`x86_64-pc-windows-msvc`）
- **Visual Studio Build Tools**（C++ 桌面开发组件）与 **WebView2 Runtime**
- **.NET 10 SDK**（用于编译 Windows 邮件后台服务）

### 2. 安装前端依赖
```powershell
npm ci
```

### 3. 本地开发运行
先编译邮件后台服务，再启动 Tauri 开发窗口：
```powershell
dotnet publish windows-mail-service\CoursePlanner.MailService.csproj -c Release -r win-x64 --self-contained true -p:PublishSingleFile=true -p:IncludeNativeLibrariesForSelfExtract=true -o src-tauri\resources\mail-service
npm run tauri dev
```

### 4. 运行测试与检查
```powershell
npx tsc --noEmit
npm test
npm run build
cargo check --manifest-path src-tauri\Cargo.toml --all-targets
cargo test --manifest-path src-tauri\Cargo.toml --lib
```

### 5. 编译 Release 与生成 Windows 安装程序
> **注意**：`src-tauri/resources/mail-service/CoursePlanner.MailService.exe` 属于构建产物，不会提交到 Git。打包前**必须先执行 `dotnet publish`** 将邮件服务发布到该目录，否则生成的安装包将不包含邮件后台服务。

```powershell
# 1. 安装依赖
npm ci

# 2. 发布自包含单文件 Windows 邮件后台服务
dotnet publish windows-mail-service\CoursePlanner.MailService.csproj -c Release -r win-x64 --self-contained true -p:PublishSingleFile=true -p:IncludeNativeLibrariesForSelfExtract=true -o src-tauri\resources\mail-service

# 3. 编译 Release 并打包 NSIS 安装程序
npx tauri build --bundles nsis
```

打包完成后，安装包位于：
```text
src-tauri\target\release\bundle\nsis\HKUST Scheduler_0.2.0_x64-setup.exe
```

静默安装命令示例：
```powershell
Start-Process -FilePath "src-tauri\target\release\bundle\nsis\HKUST Scheduler_0.2.0_x64-setup.exe" -ArgumentList "/S" -Wait
```
