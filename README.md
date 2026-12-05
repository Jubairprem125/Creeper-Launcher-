<p align="center">
  <img src="packaging/android/res/drawable-nodpi/launcher_icon.png" width="150" alt="Creeper Launcher Logo" />
</p><h1 align="center">Creeper Launcher</h1><p align="center">
  <strong>Launch Your World.</strong>
</p><p align="center">
  <img src="https://img.shields.io/badge/Release-v1.0.2-4ADE80?style=for-the-badge&logo=android&logoColor=white" alt="Release v1.0.2" />
  <img src="https://img.shields.io/badge/Android-9.0%2B-3DDC84?style=for-the-badge&logo=android&logoColor=white" alt="Android 9+" />
</p><p align="center">
  <img src="https://img.shields.io/badge/Rust-2024-B7410E?style=for-the-badge&logo=rust&logoColor=white" alt="Rust" />
  <img src="https://img.shields.io/badge/Minecraft%20Java-26.3-5D9C3F?style=for-the-badge&logo=minecraft&logoColor=white" alt="Minecraft Java Edition" />
  <img src="https://img.shields.io/badge/Rendering-wgpu-8B5CF6?style=for-the-badge" alt="wgpu" />
  <img src="https://img.shields.io/badge/License-ARR-red?style=for-the-badge" alt="All Rights Reserved" />
</p><p align="center">
  <strong>Powered by Rust · Built for Android · Made for Minecraft</strong>
</p>---

About

Creeper Launcher is a native Android launcher for Minecraft: Java Edition, built with Rust.

It combines a Minecraft-inspired interface with customizable mobile controls, modern graphics rendering, file management, and Java multiplayer support.

Creeper Launcher is designed to bring a desktop-style Minecraft experience to Android devices.

Features

Game & Multiplayer

- Minecraft: Java Edition support
- Java multiplayer server connection
- LAN world connection
- Online and offline mode support

Mobile Controls

- Dynamic joystick
- Fixed D-pad
- Bedrock-style touch controls
- Virtual pointer
- Customizable on-screen control layout
- Adjustable button size and opacity
- Keyboard, mouse, and gamepad support

Graphics & Performance

- Rust-based engine
- "wgpu" rendering
- Vulkan and OpenGL ES support
- Dynamic resolution scaling
- Frame rate configuration
- Battery Saver mode
- Chunk upload optimizations

File Management

- Android Storage Access Framework (SAF)
- File and folder import
- Folder export as ZIP
- Copy, move, rename, and delete operations
- Integrated file manager
- Resource pack and world management

Launcher

- Installed game management
- GitHub release update detection
- APK download and installation flow
- Changelog viewer

---

Platform Support

Component| Details
Platform| Android
Minimum Android| Android 9.0
Android API| 28–35
Game| Minecraft: Java Edition
Language| Rust
Rendering| wgpu
Graphics APIs| Vulkan / OpenGL ES
Architecture| ARM64 / ARMv7

---

Building from Source

Requirements

- Android SDK
- Android Build-Tools 35.0.0+
- Android NDK r28+
- Rust 1.90+
- JDK 17 or 21
- Python 3.10+
- Android Rust targets:
  - "aarch64-linux-android"
  - "armv7-linux-androideabi"

Build ARM64 APK

python3 tools/android_build.py --abi arm64-v8a --profile release

Build ARMv7 APK

python3 tools/android_build.py --abi armeabi-v7a --profile release

APK Output

packaging/android/build/outputs/apk/

For detailed build instructions, see "Android Build Guide" (docs/android.md).

---

Contributing

Contributions, bug reports, and suggestions are welcome.

Before contributing, please review:

"Contribution Guidelines" (CONTRIBUTING_ANDROID.md)

Run the available tests:

python3 -m unittest discover -s tests -p 'test_android*.py'

Check the public repository files:

python3 tools/check_public_tree.py

---

License

All Rights Reserved (ARR)

Copyright © 2026 Jubair Ahmed.

Creeper Launcher and its original source code, design, interface, graphics, branding, and documentation are proprietary.

You may not copy, modify, redistribute, sublicense, or commercially use the original Creeper Launcher materials without prior written permission from the copyright owner, except where permitted by applicable law.

Third-party components remain subject to their respective licenses.

See the "LICENSE" (LICENSE) file for details.

---

Disclaimer

Creeper Launcher is an independent project.

Minecraft is a trademark of Mojang Synergies AB. Creeper Launcher is not affiliated with, endorsed by, sponsored by, or officially connected to Mojang or Microsoft.

Minecraft and third-party assets remain the property of their respective owners.

---

Contact

Developer: Jubair Ahmed
Email: jubairprem20@gmail.com

---

<p align="center">
  <strong>Creeper Launcher</strong>
  <br />
  Powered by Rust. Built for Android. Made for Minecraft.
</p>
