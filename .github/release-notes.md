# SSDP 设备搜索

给现场人员使用的跨平台 SSDP 局域网设备搜索工具。双击运行，无需安装 Rust、Python、Node、.NET 等任何运行时。

## 下载

| 平台 | 文件 | 说明 |
| --- | --- | --- |
| Windows x64 | `ssdp-device-search-windows-x64.exe` | 单个 exe，放到任意目录双击运行 |
| macOS（Intel + Apple Silicon） | `SSDP-Device-Search-macos-universal.dmg` | 推荐；打开后把“SSDP 设备搜索.app”拖入“应用程序”或任意目录 |
| macOS（Intel + Apple Silicon） | `SSDP-Device-Search-macos-universal.zip` | 解压后得到“SSDP 设备搜索.app” |

macOS 版本是 Universal 二进制（`x86_64` + `arm64`），Intel Mac 与 Apple Silicon Mac 共用同一个安装包，不需要 Rosetta。

## 首次打开与安全提示

- **Windows**：如果出现“Windows 已保护你的电脑”，点击“更多信息 → 仍要运行”。防火墙弹窗请勾选“专用网络”并允许访问。
- **macOS**：首次打开若被 Gatekeeper 拦截，到“系统设置 → 隐私与安全性”点击“仍要打开”，或右键 App → 打开。首次搜索若提示“允许查找本地网络上的设备”，请点“允许”。
- 设备主页通常是 HTTPS 自签证书，浏览器会提示证书警告，需要手动继续访问。

## 使用提示

- 点击“搜索设备”，程序会在约 4.5 秒内收集同一局域网内所有应答 SSDP 的设备（摄像机、路由器、打印机、电视盒子等）。
- 每张卡片显示 IP、可点击主页链接、LOCATION、USN、ST、SERVER、CACHE-CONTROL，以及读取到的名称/型号和序列号。
- 点击主页链接会用系统默认浏览器打开；可复制 IP 与链接。
- 无结果时请确认电脑与设备在同一网段/VLAN，并确认防火墙放行 UDP 1900 与设备应答。

完整说明、构建方法见仓库 [README](https://github.com/Jiaweixu2012/SSDPDeviceSearch#readme)。
