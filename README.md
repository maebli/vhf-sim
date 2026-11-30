# VHF-Sim

VHF-Sim is a desktop simulator for practicing maritime VHF and digital selective calling (DSC). This Rust and egui fork continues [Mario Konrad’s Simrad RD68 simulator](https://github.com/mariokonrad/vhf-sim). Calls travel between simulated stations on the computer or over TCP.

![Radio console with channel 16 selected, a channel keypad and DSC controls](doc/vhf-sim.png)

## Run

Install Rust 1.95 or later with Cargo. On Windows, use the MSVC toolchain and Visual Studio C++ Build Tools. On macOS, install the Xcode Command Line Tools. On Ubuntu, install the native build dependencies first.

```sh
sudo apt-get install build-essential pkg-config libasound2-dev libxkbcommon-x11-dev libwayland-dev libgl1-mesa-dev
```

From the repository directory, run the simulator.

```sh
cargo run --release --locked
```

To lock the vessel MMSI for one session, run `cargo run --release --locked -- --mmsi 232123456`. The [desktop workflow](https://github.com/maebli/vhf-sim/actions/workflows/desktop.yml) also builds native executables. Open a successful run and download the artifact for your operating system. On Linux and macOS, extract the enclosed tar archive to preserve execute permissions.

## Practice a call

1. Open **Settings** and enter a nine-digit vessel MMSI. Use **GPS** to select a simulated fix, enter a manual position or practice signal loss.
2. Open **Radio** and select **DSC call**. The routine call starts with the local shore station as its destination. Choose a working channel and select **Transmit call**.
3. Open **Shore station** and select **Acknowledge**. Return to **Radio** to see the assigned channel. **Call log** records both messages.
4. To practice receiving, select **Send from shore**. On the radio, select **Accept & tune** to handle the incoming call.

The radio supports individual, group, safety, urgency and distress calls. Open the distress cover, select the nature of distress and hold the send button for five seconds. Exam mode suppresses repeat distress alerts. The directory stores station names and MMSIs. Settings and directory entries persist between sessions.

Use the number keys to enter a channel, Enter to tune, Escape to cancel and F11 for full screen. From the radio console, F1 opens DSC, F2 opens GPS, F3 opens the directory and F4 opens the log.

## Connect two simulators

Start two instances with different MMSIs. On one instance, open **Network** and select **Start hub**. On both instances, select **Connect**. The default address is `127.0.0.1:9540`. For a LAN exercise, bind the hub to its LAN IP and port and enter that address on each vessel. A connected vessel sends its calls through the hub. The hub uses the original simulator’s 89-byte TCP message format.

## License

Copyright © 2021 Mario Konrad. Distributed under the [GNU General Public License, version 3](LICENSE).
