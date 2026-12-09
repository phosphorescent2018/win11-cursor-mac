# w11cursor

macOS 状态栏上的 Win11 概念版光标调色板，核心与界面全部用 Rust 实现。

它读取 Mousecape 的 cape，生成 24 种颜色 × 明/暗两套共 48 个光标主题，并通过状态栏菜单或命令行切换。菜单里直接显示实际光标预览，而不是纯色块。

## 功能

- 24 色 × 明/暗主题，共 48 个 cape
- 状态栏菜单，左键点选颜色，菜单行内嵌实际光标预览
- `w11cursor apply <slug>` 按颜色名切换
- 按小时自动轮换，可配置间隔
- 跟随当前 macOS 明暗外观选择 light/dark 主题
- 纯 Rust：`muda` + `tray-icon` + `tao` 菜单栏，`objc2` 调用 macOS 原生 API

## 依赖

- macOS
- [Mousecape](https://github.com/alexzielenski/Mousecape)（外部依赖，不随本仓库分发）
- Windows 11 概念版光标素材：请自行从作者 [Jepri Creations](https://jepricreations.com/products/w11-cursor-concept-free) 获取并转换为 Mousecape 的 `.cape`

> 本仓库**不包含**任何第三方 `.cape` / `.cur` / `.ani` 光标美术资源，也不包含 Mousecape.app。仓库里的 MIT 许可证只覆盖 Rust 源码。

## 构建

```bash
git clone https://github.com/phosphorescent2018/win11-cursor-mac.git
cd win11-cursor-mac
cargo build --release
```

产物为 `target/release/w11cursor`。

## 使用

```bash
# 启动状态栏菜单
w11cursor menu

# 查看当前颜色和轮换状态
w11cursor status

# 从基础 cape 生成 48 个主题和菜单预览
w11cursor palette
w11cursor previews

# 应用颜色
w11cursor apply mist-blue
w11cursor apply white
w11cursor apply off

# 自动轮换
w11cursor rotate start
w11cursor rotate stop
w11cursor rotate status
w11cursor rotate next
w11cursor rotate interval 600
```

`palette` / `previews` 依赖 Mousecape 目录中的基础 cape；仓库不附带这些素材。默认位置为：

- 调色板：`~/Library/Application Support/Mousecape/palette.json`
- 轮换 cape：`~/Library/Application Support/Mousecape/capes/rotate/`
- 菜单预览：`~/Library/Application Support/Mousecape/cursor-previews/`
- 轮换状态：`~/Library/Application Support/Mousecape/rotate-state`
- 日志：`~/Library/Logs/w11cursor*.log`

## 作为 app bundle 运行

仓库不附带 app bundle 或 LaunchAgent。若要让登录时自动启动状态栏菜单，可自行创建 `$HOME/Applications/CursorPalette.app`，把 `target/release/w11cursor` 放到 `Contents/MacOS/CursorPalette`，再写一个 `LSUIElement=true` 的 `Info.plist` 并执行 ad-hoc 签名：

```bash
APP="$HOME/Applications/CursorPalette.app"
mkdir -p "$APP/Contents/MacOS"
cp target/release/w11cursor "$APP/Contents/MacOS/CursorPalette"
codesign --force --deep --sign - "$APP"
```

## 许可证与第三方说明

Rust 源码使用 [MIT License](LICENSE)。

- 本仓库不包含 Windows 11 概念版光标素材；素材版权归 Jepri Creations，使用和再分发请遵守作者条款。
- Mousecape 是 Alex Zielenski 的独立项目，本仓库不打包、不修改其二进制；其许可证单独适用。
- Windows 是 Microsoft Corporation 的商标。本项目与 Microsoft 无关联，也不代表其官方产品。
