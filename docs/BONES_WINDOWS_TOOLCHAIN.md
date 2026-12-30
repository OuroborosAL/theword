# Bones Windows 编译环境

记录日期：2026-12-30。

Bones 引擎在仓库外：`C:\World\bones-games-engine`。本仓库只放画面层 `view/`。这个项目跑 Windows 本地程序，验收看 `.exe` 能不能编出来、能不能启动。

## 当前决定

**LLVM 官方一旦发布 x64 Windows 的 23.1.8 或更新安装包，计划把默认编译器换成官方包。**

替换要等本地 Windows 程序验证通过后再切。在那之前，继续用现在的 MSYS2 Clang 23.1.8。MSYS2 先留着，作为官方包验证失败时的后备。

现在不换，是因为 2026-12-30 核对过：LLVM 最新发布是 `llvmorg-23.1.8`，Windows 包只有 ARM64 的 `clang+llvm-23.1.8-aarch64-pc-windows-msvc`，没有 x64 的 `windows-msvc` 压缩包，也没有 x64 的 `win64.msi`。winget 上的官方 LLVM 仍是 23.1.7。Bones 的建模工具拒绝 23.1.0 到 23.1.7，因为这些版本可能把循环编出错误代码。

## 现在实际在用什么

| 用途 | 当前工具 | 路径 |
| --- | --- | --- |
| Blood 编译器 | 0.0.26 | `C:\Users\12257\.blood\toolchains\v0.0.26\bin\blood.exe` |
| Blood 标准库 | std-store | `C:\Users\12257\.blood\toolchains\v0.0.26\share\blood\std-store` |
| Clang / `lld-link` | MSYS2 UCRT64，23.1.8 | `C:\msys64\ucrt64\bin\` |
| Windows 程序要的头文件和库 | VS 2022 Build Tools + Windows SDK 10.0.26100 | `INCLUDE`、`LIB` |

用户环境变量已经指向这套工具：`BLOOD_CC`、`BLOOD_STD_STORE`、`BLOOD_CACHE_MAX_GB=40`、`INCLUDE`、`LIB`。

2026-12-30 已验证：

- `blood check starter.main` 通过
- `blood build starter.main --release -o build/starter.exe` 通过，生成了 Windows 程序

编 Windows 程序时，Clang 的目标是 `x86_64-pc-windows-msvc`，并使用已有的 MSVC 头文件和库。

## 什么时候替换

同时满足下面几条，才开始替换：

1. LLVM 官方发布 **x64 Windows** 包，版本 **23.1.8 或更新**。可接受的名字包括 `LLVM-23.1.8-win64.msi`、`clang+llvm-23.1.8-x86_64-pc-windows-msvc.tar.xz`，或更新版本的同类文件。
2. 包装里有 `clang.exe`、`lld-link.exe`。
3. `clang --version` 显示 23.1.8 或更新。

下面这些情况继续用 MSYS2，不替换：

- 只有 ARM64 Windows 包
- 官方包仍是 23.1.7 或更早
- 装上之后，下面的本地程序验证失败

## 替换步骤

1. 先安装官方 LLVM，先不卸载 MSYS2。
2. 把 `BLOOD_CC` 和 PATH 改到官方 LLVM 的 `bin`。
3. 在 `C:\World\bones-games-engine` 重跑：
   - `blood build starter.main --release -o build/starter.exe`
   - `blood build theword_view.main --release -o build/theword_view.exe`
4. 两个 Windows 程序都编出来，才把官方 LLVM 记成默认编译器，并改这份记录的日期和路径。
5. MSYS2 继续保留，直到官方路线至少再成功用过一轮。确认不再需要后，再决定是否卸载。

## 以后核对官方包

看 LLVM 发布页：<https://github.com/llvm/llvm-project/releases>

要找的是 x64 Windows 文件名里带 `x86_64-pc-windows-msvc` 或 `win64.msi` 的包，并且版本号至少是 23.1.8。
