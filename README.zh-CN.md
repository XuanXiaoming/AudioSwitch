# AudioSwitch

windows上使用的音频设备切换的轻量工具：耳机连上自动成为默认输出/输入设备，断开后自动回退到之前使用的设备；全局快捷键手动循环切换，当前设备每次变化都会弹出屏幕提示，常驻托盘菜单只有 4 行。

Rust 实现：常驻核心为纯 Win32（事件驱动、无轮询），设置窗口使用 [GPUI Kit](https://github.com/longbridge/gpui-kit)（与 [Argus](https://github.com/Ray-lea/Argus) 相同的原生 UI 技术栈，Apache-2.0）。

[English](README.md) · [架构说明](docs/architecture.md) · [更新日志](CHANGELOG.md)

## 功能

- **自动切换**：基于 `IMMNotificationClient` 事件，不轮询。
  - 600 ms 去抖 + 再次确认，兼容蓝牙耳机 1–3 秒的 A2DP 建链延迟。
  - 回退栈：当前默认设备断开时，回退到最近用过且仍在线的合格设备。
  - 切换后校验：如果 Windows 或驱动在自动切换后很快把默认设备回滚（例如某个端点显示在线、但物理耳机未开机），程序会检测到、把该设备从回退历史中移除，并纠正提示内容。
  - 每设备规则：**自动**（默认）/ **优先**（连接期间总是胜出）/ **忽略**（不参与自动切换与快捷键循环）。
- **全局快捷键**：输入、输出各自循环切换，可自定义并做占用检查。
  - 默认：输出 `Ctrl+Alt+↓/↑`，输入 `Ctrl+Alt+→/←`。
- **任何变更都弹 OSD**：快捷键、托盘菜单、自动切换、Windows 设置或其他程序导致当前输出/输入变化时，都会在鼠标所在显示器底部弹出圆角胶囊（方向 + 设备名），鼠标穿透、不抢焦点。
- **设置窗口**（`AudioSwitchSettings.exe`，按需启动、关窗即退出）：
  - **通用**：语言、主题、开机启动、启动时最小化到托盘、置顶窗口、自动切换总开关、切换提示开关。
  - **设备**：实时显示当前输出/输入、三态规则、循环顺序、蓝牙免提输出（HFP）开关及内联说明。
  - **快捷键**：点击录制、冲突/重复提示、恢复默认。
  - **功能说明**：解释自动切换、三种规则、排序与断开回退、快捷键与提示、HFP 端点、开机启动与托盘行为。
  - **关于**：版本、许可证、源码链接。
- **四种语言**：English、简体中文、日本語、한국어（跟随系统或手动覆盖，立即生效）。
- **低占用**：常驻核心是不链接任何界面库的独立小 exe；GPUI 设置程序只在打开主界面时运行。

## 安装与升级

从 Releases 下载：

| 文件 | 说明 |
| --- | --- |
| `AudioSwitch-<version>-x64.msi` | 每用户安装到 `%LOCALAPPDATA%\Programs\AudioSwitch`，创建开始菜单快捷方式，卸载时清理开机启动注册表值。直接安装新版本即可升级。 |
| `AudioSwitch-<version>-x64-portable.zip` | 解压即可运行 `AudioSwitch.exe`，`AudioSwitchSettings.exe` 需放在同一目录。 |

MSI 未签名，首次运行可能弹 SmartScreen 提示。

## 使用

- 运行 `AudioSwitch.exe`（或开始菜单快捷方式）。首次运行自动打开主界面，之后常驻托盘。
- 右键托盘图标：直接切换输出/输入设备、打开主界面、退出。
- 快捷键循环切换，屏幕底部显示 OSD。
- 在 **设备** 页为每个设备选择规则：
  - **自动**：设备连上时切过去。
  - **优先**：只要处于连接状态，就总是优先于新连上的设备。
  - **忽略**：不参与自动切换，也不出现在快捷键/托盘循环中（仍可在 Windows 设置里手动选择）。
- 上下箭头只决定快捷键和托盘菜单的循环顺序；断开回退是另一套逻辑，永远按最近使用记录回退。
- 蓝牙耳机通常有两个输出端点：立体声 A2DP 和通话音质 HFP。HFP 输出默认隐藏，避免自动切换或循环选到低音质通道；耳机麦克风（HFP 输入）始终显示。


## 构建

前置条件：

- Rust 1.100+（`x86_64-pc-windows-gnu` 或 `x86_64-pc-windows-msvc`）
- .NET 运行时 8 或 10（仅用 WiX 5.0.2 打包 MSI 时需要）

```powershell
# 编译 release（核心 + 设置窗口）
cargo build --release -p AudioSwitch -p audioswitch-settings

# 测试（核心逻辑 + 真实音频端点枚举）
cargo test -p audioswitch-core

# release + 每用户 MSI + 便携 zip（首次自动下载 WiX 到 .tools\wix）
.\build-msi.ps1 -Version 0.3.0
```


## 项目结构

```
crates/audioswitch-core        配置、热键、i18n、切换状态机、Core Audio 互操作、开机启动
crates/audioswitch-app         AudioSwitch.exe（常驻核心：托盘、热键、OSD、自动切换）
crates/audioswitch-settings    AudioSwitchSettings.exe（GPUI 设置窗口）
assets/                icon.svg、icon-512.png、icon.ico、make_icon.py
shaders/precompiled    预编译的 GPUI D3D11 着色器字节码
installer/             每用户 MSI 的 WiX 源文件
tools/                 compile_shaders.py
docs/                  architecture.md
build-msi.ps1          构建 release、MSI 和便携 zip
```


## 实测占用

Windows 11 build 26300（x64，3840×2160 @ 150%）Release 实测：

- `AudioSwitch.exe`（常驻核心）：磁盘 1.3 MB，空闲 **1.9 MB 私有字节 / 12.6 MB 工作集**，6 个线程，20 秒空闲 CPU 0 ms（单核 0%）。
- `AudioSwitchSettings.exe`（GPUI）：磁盘 8.8 MB，打开时约 71 MB 工作集 / 82 MB 私有；空闲在非“设备”页约单核 1.1%，在“设备”页轮询实时状态时约 1.5%；关窗即退出。


## 致谢

- 喇叭图标：[Lucide](https://github.com/lucide-icons/lucide) `volume-2`，ISC License（见 [assets/ICON_LICENSE.txt](assets/ICON_LICENSE.txt)）。
- 界面框架：[GPUI Kit](https://github.com/longbridge/gpui-kit) / GPUI，Apache-2.0。
- 架构参考：[SoundSwitch](https://github.com/Belphemur/SoundSwitch)（GPL-2.0），未复制其代码。


## 许可证

MIT OR Apache-2.0 双许可，任选其一。
