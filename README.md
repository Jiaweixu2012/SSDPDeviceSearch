# SSDP 设备搜索

[![build](https://github.com/Jiaweixu2012/SSDPDeviceSearch/actions/workflows/build.yml/badge.svg)](https://github.com/Jiaweixu2012/SSDPDeviceSearch/actions/workflows/build.yml)

给现场人员使用的 SSDP 局域网设备搜索工具。双击运行，无需安装 Rust、Python、Node、.NET 等任何运行时。

**下载：[GitHub Releases](https://github.com/Jiaweixu2012/SSDPDeviceSearch/releases)**

| 平台 | 文件 |
| --- | --- |
| Windows x64 | `ssdp-device-search-windows-x64.exe` |
| macOS（Intel + Apple Silicon 通用） | `SSDP-Device-Search-macos-universal.dmg` 或 `.zip` |

macOS 版本是 Universal 二进制（`x86_64` + `arm64`），Intel 和 Apple Silicon 共用同一个安装包，不需要 Rosetta。

## 使用

1. 设备插上网线并拿到 IP，确认电脑与设备在同一网段。
2. 双击运行，点击 **搜索设备**。约 4.5 秒内会列出局域网内所有应答 SSDP 的设备：摄像机、路由器、打印机、电视盒子等都会显示。
3. 每张卡片显示 IP、主页链接、名称/型号与序列号（可读取时），以及 LOCATION、USN、ST、SERVER、CACHE-CONTROL。
4. 点击蓝色 **主页** 链接，用默认浏览器打开设备页面；也可以复制 IP 或链接。
5. 再次点击 **重新搜索** 刷新列表；拔掉的设备不会继续显示。

- 主页链接取自 LOCATION 的根地址，例如 `http://192.168.2.135:80/device_description.xml` → `http://192.168.2.135/`；LOCATION 不可用时回退 `http://<设备IP>/`。
- 只搜索 SSDP（UDP 1900），不涉及 ONVIF WS-Discovery（3702）。
- 设备主页通常是 HTTPS 自签证书，浏览器会提示证书告警，手动继续访问即可。

## 首次打开提示

- **Windows**：出现“Windows 已保护你的电脑”时，点击 **更多信息 → 仍要运行**；防火墙弹窗请勾选 **专用网络** 并允许访问。
- **macOS**：若被 Gatekeeper 拦截，到 **系统设置 → 隐私与安全性** 点 **仍要打开**（或右键 App → 打开）；首次搜索提示“允许查找本地网络上的设备”时点 **允许**。

## 搜索不到设备？

- 确认电脑与设备在同一网段 / VLAN，且没有开启 AP 隔离、客户端隔离。
- 允许程序通过防火墙（UDP 1900 出站及设备应答入站）；macOS 检查 **系统设置 → 隐私与安全性 → 本地网络**。
- 暂时关闭 VPN 或虚拟机网桥再试；设备本身需要能响应 SSDP M-SEARCH。
- 无设备应答时，界面会显示“未发现 SSDP 设备，请检查是否在同一网段”。

## 开发与构建

需要 Rust 1.95+。日常命令：

```bash
cargo test --locked
cargo run --release
cargo run --example scan_cli   # 命令行诊断，只打印原始 SSDP 应答
```

- **Windows x64**：`cargo build --release --locked`（MSVC 工具链），产物为 `target\release\ssdp-device-search.exe`。
- **macOS Universal**：`bash scripts/build-macos.sh`，自动测试、编译 arm64 + x86_64、合并并用 `lipo` 打包，在 `dist/` 生成 `.app`、`.zip`、`.dmg`。
- **CI / 发布**：`.github/workflows/build.yml` 在 push 到 `main`、PR 或手动触发时自动测试并构建两平台；推送 `v*` 标签后额外运行 `release` 任务，把 exe、zip、dmg 上传到 GitHub Release（发布说明来自 `.github/release-notes.md`）。

## 许可

MIT。内嵌中文字体 Noto Sans SC，SIL Open Font License 1.1，见 `assets/OFL-NotoSansSC.txt`。
