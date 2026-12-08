// Hardware probe (not a test): needs a connected SteelSeries keyboard.
//
// Run with `cargo run --example keybind_readback` to find out how a keyboard answers.
//
// Three things are not established yet, and all three need the hardware:
//
// 1. where the answer of a read of the live key bindings comes from: the feature report or the interrupt
//    endpoint;
// 2. whether the keyboard answers a read of its on-board profile at all (`00 83 01` on the 2022+ family,
//    the `0x85` pull on the legacy one). Without a read-back a profile write replaces every other
//    setting of the keyboard, so it stays disabled until this answers;
// 3. whether the index a macro binding carries - the ordinal of the record times seven - is what the
//    firmware resolves.
//
// The probe sends the requests GG sends and dumps what comes back, on both transports. The output is the
// input for the rest of the work: paste it as it is.

use opengg::devices::hid_reports::{MappingFunction, MappingLayer};
use opengg::devices::{DeviceManager, DeviceType};

/// The first bytes of an answer, as hex.
fn head(bytes: &[u8], count: usize) -> String {
    bytes
        .iter()
        .take(count)
        .map(|byte| format!("{byte:02x}"))
        .collect::<Vec<String>>()
        .join(" ")
}

/// The bytes of an answer that are not zero, and where they are.
fn non_zero(bytes: &[u8], count: usize) -> String {
    bytes
        .iter()
        .enumerate()
        .filter(|(_, byte)| **byte != 0)
        .take(count)
        .map(|(index, byte)| format!("{index}:{byte:02x}"))
        .collect::<Vec<String>>()
        .join(" ")
}

fn main() -> anyhow::Result<()> {
    let manager = DeviceManager::new()?;
    let info = manager
        .first_device_of_type(DeviceType::Keyboard)
        .ok_or_else(|| anyhow::anyhow!("No keyboard found"))?;

    println!("Device: {} (product ID 0x{:04x})", info.name, info.product_id);
    println!("Path: {}", info.path);

    let keyboard = manager.open_keyboard(info)?;

    for layer in [MappingLayer::Base, MappingLayer::Meta] {
        println!("\n=== live key bindings, layer 0x{:02x} ===", layer.wire_byte());
        match keyboard.probe_live_mappings(layer) {
            Ok(answers) => {
                if answers.is_empty() {
                    println!("no answer arrived on any transport");
                }
                for (transport, bytes) in answers {
                    println!("--- {transport}: {} bytes ---", bytes.len());
                    println!("  head: {}", head(&bytes, 32));
                    println!("  not zero: {}", non_zero(&bytes, 24));
                }
            }
            Err(error) => println!("the probe failed: {error}"),
        }

        match keyboard.read_live_mappings(layer) {
            Ok(entries) => {
                println!("--- {} bindings read ---", entries.len());
                for entry in entries {
                    let action = MappingFunction::from_byte(entry.function);
                    if action == MappingFunction::Unbound {
                        continue;
                    }
                    println!(
                        "  HID 0x{:02x}  {:<14}  codes {:02x?}",
                        entry.hid_code,
                        action.name(),
                        entry.key_codes
                    );
                }
            }
            Err(error) => println!("the read failed: {error}"),
        }
    }

    println!("\n=== on-board profile ===");
    match keyboard.probe_onboard_profile(0) {
        Ok(answers) => {
            if answers.is_empty() {
                println!("no answer arrived on any transport: the profile cannot be read back");
            }
            for (transport, bytes) in answers {
                println!("--- {transport}: {} bytes ---", bytes.len());
                println!("  head: {}", head(&bytes, 32));
                println!("  not zero: {}", non_zero(&bytes, 24));
            }
        }
        Err(error) => println!("the probe failed: {error}"),
    }

    Ok(())
}
