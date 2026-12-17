# SSDP 设备搜索

[![build](https://github.com/Jiaweixu2012/SSDPDeviceSearch/actions/workflows/build.yml/badge.svg)](https://github.com/Jiaweixu2012/SSDPDeviceSearch/actions/workflows/build.yml)

给现场人员使用的跨平台桌面小工具：**双击启动 → 点击“搜索设备” → 查看同一局域网内所有应答 SSDP 的设备**。  
每台设备会显示 IP 地址、可点击的主页链接，以及 LOCATION、USN、ST、SERVER、CACHE-CONTROL 等协议字段；如果能从设备描述 XML 中读到名称和型号，也会一并显示。

- 纯 Rust 实现（eframe / egui 原生小窗口），**运行阶段不依赖 Rust、Python、Node、.NET 或任何外部运行时**
- Windows x64：单个 `.exe`，GUI 模式不弹控制台窗口
- macOS：可双击的 `.app`（Apple Silicon + Intel Universal），同时提供 zip 与 dmg
- 只做 SSDP（UDP 1900）；不涉及 ONVIF WS-Discovery（UDP 3702）

## 交付产物

| 平台 | 获取方式 | 说明 |
| --- | --- | --- |
| Windows x64 + macOS Universal | **GitHub Releases**：<https://github.com/Jiaweixu2012/SSDPDeviceSearch/releases> | 正式发布版本，公开下载无需登录；包含 Windows exe 与 macOS dmg / zip |
| macOS Universal（本机） | `dist/SSDP-Device-Search-macos-universal.dmg` / `.zip` / `dist/SSDP 设备搜索.app` | 本地构建的 Universal（arm64 + x86_64）产物；dmg 打开后把 app 拖入“应用程序”或任意目录 |
| Windows x64（CI artifact） | GitHub Actions Artifact `ssdp-device-search-windows-x64` | 由 CI 的 `windows-latest` 自动构建的单个 exe；下载 artifact 需登录 GitHub |
| macOS Universal（CI artifact） | GitHub Actions Artifact `ssdp-device-search-macos-universal` | CI 在 `macos-latest` 上重新打包的 zip 与 dmg；下载 artifact 需登录 GitHub |

> `dist/` 不纳入 git（见 `.gitignore`），避免把二进制提交进公开仓库。本机（macOS）只构建 macOS 版本，**不需要在本地安装 Windows 编译器**；Windows exe 和 macOS CI 产物都由 **GitHub Actions** 自动产出，打 `v*` 标签后自动发布到 GitHub Releases。

公开仓库：<https://github.com/Jiaweixu2012/SSDPDeviceSearch>

```bash
git clone git@github.com:Jiaweixu2012/SSDPDeviceSearch.git
cd SSDPDeviceSearch
```

## 现场使用

1. 把设备插上网线，确认它已通过 DHCP 拿到 IP，并且和电脑在同一网段。
2. 双击程序启动（macOS 首次打开的安全提示见下文）。
3. 点击 **“搜索设备”**。程序会向 `239.255.255.250:1900` 发送 SSDP M-SEARCH，并在约 4.5 秒内持续收集应答；设备会边应答边出现在列表里。
4. 列表中每张卡片包含：
   - **IP** 与“复制 IP”按钮
   - **主页** 链接（点击用系统默认浏览器打开）与“复制链接”按钮
   - 设备名称 / 型号（如果设备描述 XML 可读）
   - LOCATION、USN、ST、SERVER、CACHE-CONTROL（可选中复制）
5. 再次点击 **“重新搜索”** 会清空旧列表并重新搜索；搜索过程中也可以点击，旧的搜索会被取消，迟到的结果不会混进新列表。
6. 没有设备应答时，界面会提示：**“未发现 SSDP 设备，请检查是否在同一网段”**。

主页链接的推导规则：取 LOCATION 的 `scheme://host[:port]/`，去掉路径与默认端口。例如：

```
http://192.168.2.135:80/device_description.xml  ->  http://192.168.2.135/
```

LOCATION 缺失、非法或不是 http(s) 时，主页回退为 `http://<设备IP>/`。设备主页通常是 HTTPS 自签证书，浏览器会弹出证书警告，需要现场人员手动选择继续访问；本工具不会绕过浏览器的证书警告。

## 首次运行的系统安全提示

程序没有购买代码签名证书，首次运行出现系统提示属于正常现象。

### Windows（SmartScreen / 防火墙）

- 如果出现蓝色提示 **“Windows 已保护你的电脑”**：点击 **“更多信息” → “仍要运行”**。
- 如果防火墙弹窗询问是否允许网络访问：勾选 **“专用网络”** 并点击 **“允许访问”**。不允许的话，搜索请求可能发得出去，但收不到设备应答。
- 如果已经误点“取消”：到 **Windows 安全中心 → 防火墙和网络保护 → 允许应用通过防火墙** 中找到本程序（或重新运行一次触发弹窗）。

### macOS（Gatekeeper / 本地网络）

- 首次双击若提示 **“无法打开，因为 Apple 无法检查其是否包含恶意软件”** 或类似信息：
  - 打开 **系统设置 → 隐私与安全性**，在“安全性”区域点击 **“仍要打开”**，再确认一次；或
  - 在 Finder 中右键（Control + 点击）应用 → **打开** → 在弹窗中再次点 **打开**。
- macOS 15 及以上首次搜索时可能弹出 **“允许‘SSDP 设备搜索’查找本地网络上的设备吗？”**，请点 **“允许”**。  
  如果误点了拒绝：到 **系统设置 → 隐私与安全性 → 本地网络**，打开本应用的开关，然后重新搜索。
- 如果 App 是从网络下载并被加上了隔离属性，确认信任来源后也可以执行：

  ```bash
  xattr -dr com.apple.quarantine "/Applications/SSDP 设备搜索.app"
  ```

  这是可选的放行手段，不会影响程序功能。

## 局域网、防火墙与组播注意事项

- **协议与端口**：SSDP 使用 UDP **1900**，IPv4 组播地址 **239.255.255.250**。程序从每个可用 IPv4 网卡向该组播地址发送 M-SEARCH，设备把 HTTP 200 应答**单播**回程序绑定的本机 IP 和临时端口。
- **防火墙**：Windows 防火墙 / 第三方安全软件需要允许本程序发起 UDP 1900 出站，并允许设备应答回到本程序的临时 UDP 端口（应用级“允许通过防火墙”即可）。macOS 需要允许“本地网络”。被防火墙拦掉时通常表现为一直“未发现设备”。
- **同网段 / VLAN**：SSDP 组播默认不跨 VLAN / 三层路由。电脑和设备需要处于同一二层网段；划分了 VLAN、开启了 AP 隔离 / 客户端隔离、或交换机 IGMP Snooping 配置严格时，组播可能被丢弃。
- **多网卡 / VPN / 虚拟机**：程序会枚举本机所有非回环 IPv4 接口（Wi-Fi、有线、VPN、Docker/虚拟机网桥等）并逐一发送，避免默认路由只走错网卡。如果开了 VPN 或虚拟机网桥，列表中可能看到虚拟网络里的应答，或某些接口发送失败；程序会忽略个别坏接口，全部失败时给出错误提示。
- **设备侧**：设备必须监听 SSDP 并响应 M-SEARCH（`ST: ssdp:all`）。只广播 NOTIFY、不回应 M-SEARCH 的设备不会出现；只支持 ONVIF WS-Discovery（3702）而不支持 SSDP 的设备也不会出现。
- **无结果排查顺序**：确认网线和 DHCP → 确认电脑与设备同网段（例如都在 `192.168.2.x`）→ 放行防火墙 / 本地网络权限 → 暂时关闭 VPN / 切换 Wi-Fi 与有线再试。

## 从源码构建

### 通用要求

- Rust **1.95 或更新**（`rustup` 安装的 stable 即可）与 Cargo
- 首次构建需要访问 crates.io 下载依赖
- 运行时不需要任何额外依赖

### Windows x64 构建（由 CI 自动执行）

本机无需安装 Windows 交叉编译工具链；下面的步骤已写入 GitHub Actions 的 `windows-x64` 任务并自动执行，也可以在有 Windows 开发机的环境中手动复现。要求安装 Visual Studio Build Tools（勾选“使用 C++ 的桌面开发”），使用默认的 MSVC 工具链。项目已在 `.cargo/config.toml` 中为 `x86_64-pc-windows-msvc` 打开静态 CRT，产物不依赖 VC++ 运行库。

```powershell
rustup default stable-msvc
cargo test --locked
cargo build --release --locked

# 产物：target\release\ssdp-device-search.exe
New-Item -ItemType Directory -Force dist | Out-Null
Copy-Item target\release\ssdp-device-search.exe dist\ssdp-device-search-windows-x64.exe
```

release 构建会自动启用 `windows_subsystem = "windows"`，双击不弹控制台；`cargo run` 的 debug 构建会保留控制台，便于看日志。

### macOS Universal 构建与打包

要求 macOS + Xcode Command Line Tools（提供 `lipo`、`iconutil`、`codesign`、`hdiutil`、`ditto`）。

```bash
rustup target add aarch64-apple-darwin x86_64-apple-darwin
bash scripts/build-macos.sh
```

脚本会：

1. 运行 `cargo test --locked`
2. 分别编译 `aarch64-apple-darwin` 与 `x86_64-apple-darwin` 的 release 二进制
3. 用 `lipo` 合并成 Universal 二进制
4. 生成 `dist/SSDP 设备搜索.app`（写入 `Info.plist`、应用图标、本地网络用途说明，并做 ad-hoc 签名）
5. 生成 `dist/SSDP-Device-Search-macos-universal.zip` 与 `.dmg`

只在本机运行时也可以直接：

```bash
cargo run --release
```

### 本地产物范围

本地（macOS）只生成并交付 macOS 产物；Windows x64 由 GitHub Actions 自动构建，不需要也不建议在本地安装 MinGW 等交叉编译器。

## 发布版本（GitHub Releases）

已发布版本页面：<https://github.com/Jiaweixu2012/SSDPDeviceSearch/releases>（公开下载，无需登录）。

发布新版本（维护者推送版本标签）：

```bash
git tag -a v0.1.0 -m "SSDP 设备搜索 v0.1.0"
git push origin v0.1.0
```

推送 `v*` 标签后，Actions 会重新构建两个平台，并由 `release` 任务自动创建 GitHub Release，上传：

- `ssdp-device-search-windows-x64.exe`
- `SSDP-Device-Search-macos-universal.zip`
- `SSDP-Device-Search-macos-universal.dmg`

Release 说明来自仓库中的 `.github/release-notes.md`；标题自动使用标签名（例如“SSDP 设备搜索 v0.1.0”）。

## CI 构建（GitHub Actions）

工作流文件：`.github/workflows/build.yml`，触发条件为 push 到 `main`、推送 `v*` 标签、Pull Request、或手动 `workflow_dispatch`。每次推送自动并行构建两个平台；推送 `v*` 标签时额外运行发布任务：

- `windows-x64`（`windows-latest`）：`cargo test --locked` → `cargo build --release --locked` → 输出 artifact **`ssdp-device-search-windows-x64`**（含单个 `ssdp-device-search-windows-x64.exe`，MSVC 构建，无控制台窗口）。
- `macos-universal`（`macos-latest`）：`bash scripts/build-macos.sh` → 输出 artifact **`ssdp-device-search-macos-universal`**（含 Universal zip 和 dmg）。
- `release`（仅 `v*` 标签，`ubuntu-latest`）：等待两个构建任务成功后下载 artifacts，用 `gh release create` 创建 GitHub Release 并上传 exe、zip、dmg。

在 GitHub 仓库的 **Actions** 页面进入对应运行记录，可未登录查看运行状态；**Artifact 下载需要登录 GitHub**。正式版本请直接从 **Releases** 页面下载（公开、无需登录）。

## 实现说明

### 发现流程

- 枚举所有非回环 IPv4 接口，每个接口独立绑定本机 IP 的临时 UDP 端口，并设置 `IP_MULTICAST_IF` / TTL=4；不使用“只走默认路由”的单 socket 方案，避免多网卡选错出口。
- 回复的 M-SEARCH 报文含 `HOST`、`MAN: "ssdp:discover"`、`MX: 3`、`ST: ssdp:all`，共发送 3 次（0 / 0.6 / 1.2 秒），总收集窗口 4.5 秒。
- 所有 socket 失败时才回退到默认路由 socket；若第一次发送在所有 socket 上都失败，界面显示“搜索失败：发送 SSDP 搜索请求失败：…”而不是假装没有设备。

### 解析与去重

- 响应解析对头名大小写不敏感，支持 CRLF / LF / 单独 CR 与折行头；重复头取第一个非空值；非 200、NOTIFY、M-SEARCH、随机二进制或带非法 UTF-8 的报文不会导致崩溃。
- **设备身份 = 来源 IP + USN 中的 UUID（大小写不敏感）**，所以同一台路由器针对 rootdevice / 各种 service 的多次应答只显示一张卡片；USN 缺失时按 IP 兜底，后续收到同 IP 的 UUID 会升级合并。同一 IP 上若有多个不同 UUID 的 UPnP 设备，会分别显示卡片。
- 新搜索会清空旧列表；搜索线程通过 `scan_id` 隔离，旧搜索的迟到应答与名称读取结果会被丢弃。

### 名称 / 型号读取（可选增强）

- 只对 `http://` 的 LOCATION 发起 HTTP/1.0 GET；连接超时 0.7 秒、读写超时 0.7 秒、总预算 1.4 秒、最多读取 128 KiB，不跟随重定向。
- 在后台线程中执行，不会阻塞设备卡片出现；失败、超时、HTTPS LOCATION 或 XML 中没有名称时，只是不显示名称 / 型号，IP、主页链接和其他字段保持可用。
- 名称 / 型号会做 XML 实体解码、空白折叠、控制字符清理并按字符数截断（名称最多 80 字符，型号最多 60 字符）。

## 测试与开发

```bash
cargo test --locked          # 28 个测试：协议解析、主页推导、去重、XML/HTTP 名称读取、M-SEARCH 构造等
cargo clippy --all-targets --locked -- -D warnings
cargo run --example scan_cli # 命令行诊断：只打印原始 SSDP 应答，不启动窗口
```

`examples/scan_cli.rs` 适合在现场远程终端里排查“到底有没有 UDP 应答”。

## 项目结构

```
src/
  main.rs      eframe/egui 原生界面、后台线程与事件循环
  ssdp.rs      M-SEARCH 构造、响应解析、LOCATION 主页推导、多网卡 UDP 发现
  model.rs     设备模型、UUID 去重与字段合并、文本清洗
  details.rs   短超时 HTTP 获取与 device_description.xml 名称解析
  lib.rs
tests/
  protocol.rs  协议解析 / 主页推导 / 扫描取消语义测试
  devices.rs   去重、合并与文本清洗测试
  details.rs   XML 解析与本地 TcpListener 真实 HTTP 往返测试
examples/scan_cli.rs
assets/        Noto Sans SC 子集字体（OFL）、应用图标
scripts/build-macos.sh
.github/workflows/build.yml
```

## 已知边界

- 只扫描 IPv4 SSDP；不解析 IPv6 link-local 组播，也不做 ONVIF WS-Discovery。
- 不做导出（按需求）；不持久化上次结果。
- 主页链接直接用系统默认浏览器打开；HTTPS 自签证书告警由浏览器处理。
- 名称 / 型号不读取 HTTPS LOCATION，也不跟随跳转；部分只提供 HTTPS 描述地址的设备因此只显示 IP、主页与 SSDP 头字段。
- 第三方字体：Noto Sans SC，SIL Open Font License 1.1，见 `assets/OFL-NotoSansSC.txt`。
