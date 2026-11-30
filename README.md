# VHF-Sim

VHF-Sim is a desktop simulator for practicing maritime VHF and digital selective calling (DSC). This Rust and egui fork continues [Mario Konrad’s Simrad RD68 simulator](https://github.com/mariokonrad/vhf-sim). Calls travel between simulated stations on the computer or over TCP.

**New to the radio?** Click **Guide me through a call** above the radio. Follow the gold ring on the RD68 buttons to call Harbour. The simulated coast station replies and assigns channel 24. Allow about two minutes. For more exercises, open **Help → User guide**. [Read the illustrated guide](doc/user-guide.md)

![Radio console with channel 16 selected, a channel keypad and DSC controls](doc/vhf-sim.png)

## Run

Download the Windows executable or extract the macOS or Linux archive and launch **vhf-sim**. [Desktop downloads](https://github.com/maebli/vhf-sim/releases/latest)

### Build from source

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

Start the interactive tutorial from the radio or the Help menu. [First call instructions](doc/user-guide.md#make-your-first-call)

## Connect two simulators

The hub uses the original simulator’s 89-byte TCP message format. [Two-station setup](doc/user-guide.md#practice-with-a-second-vessel)

## License

Copyright © 2021 Mario Konrad. Distributed under the [GNU General Public License, version 3](LICENSE).
