use emu198x_sinclair_zx_spectrum_ula::{CONFIG_48K, UlaEngine};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

// Timex saves use the ULA 0.2.1 field order. ULA 0.3 adds Sinclair
// refresh-snow state, which the SCLD never arms. Keep the Timex payload
// independent of the engine's serialization and leave snow clear on load.
macro_rules! timex_snapshot_fields {
    ($($field:ident: $ty:ty),+ $(,)?) => {
        #[derive(Serialize, Deserialize)]
        #[serde(rename = "UlaEngine")]
        struct EngineSnapshot {
            $($field: $ty,)+
        }

        impl From<&UlaEngine> for EngineSnapshot {
            fn from(engine: &UlaEngine) -> Self {
                Self { $($field: engine.$field,)+ }
            }
        }

        impl From<EngineSnapshot> for UlaEngine {
            fn from(snapshot: EngineSnapshot) -> Self {
                // The owning machine reattaches its PAL or NTSC config.
                let mut engine = Self::new(&CONFIG_48K);
                $(engine.$field = snapshot.$field;)+
                engine
            }
        }
    };
}

timex_snapshot_fields! {
    pixel: u16,
    scan: u16,
    border: u8,
    beeper: bool,
    mic: bool,
    flash_counter: u8,
    flash_active: bool,
    cpu_clock: bool,
    z80_clock_high: bool,
    int_active: bool,
    bus_data: u8,
    idle: bool,
    data_reg: u8,
    attr_reg: u8,
    data_latch: u8,
    attr_latch: u8,
    data_latch_pending: u8,
    attr_latch_pending: u8,
    data_addr: u16,
    attr_addr: u16,
    video: bool,
    border_active: bool,
    border_aolatch: u8,
    vid_en: bool,
    mreq_t23: bool,
    ioreq_tw3: bool,
    z80_mreq_prev: bool,
    z80_iorq_prev: bool,
    z80_iorq_prev2: bool,
    mcycle_fall: u8,
    prev_fall_addr: u16,
    fb_width: usize,
    scld_mode: u8,
    scld_hires_ink: u8,
    data_reg2: u8,
    data_latch2: u8,
    data_latch_pending2: u8,
}

pub(super) fn serialize<S: Serializer>(
    engine: &UlaEngine,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    EngineSnapshot::from(engine).serialize(serializer)
}

pub(super) fn deserialize<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<UlaEngine, D::Error> {
    EngineSnapshot::deserialize(deserializer).map(UlaEngine::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TimexScld;
    use emu198x_bus_sinclair_zx_spectrum::Ula;
    use emu198x_sinclair_zx_spectrum_ula::CONFIG_TS2068;

    #[test]
    fn restore_retains_both_high_resolution_fetch_pipelines() {
        let mut original = TimexScld::with_config(&CONFIG_TS2068);
        original.write_ff(0x2e);
        original.engine.pixel = 13;
        original.engine.scan = 7;
        original.engine.data_latch_pending = 0xa5;
        original.engine.data_latch_pending2 = 0x5a;
        let mut resumed = TimexScld {
            engine: EngineSnapshot::from(&original.engine).into(),
            scld_reg: original.read_ff(),
        };
        resumed.reattach_config(&CONFIG_TS2068);
        assert_eq!(resumed.video_mode(), 6);
        assert_eq!(resumed.frame_timing(), original.frame_timing());
        assert_eq!(resumed.engine.pixel, 13);
        assert_eq!(resumed.engine.scan, 7);
        assert_eq!(resumed.engine.data_latch_pending, 0xa5);
        assert_eq!(resumed.engine.data_latch_pending2, 0x5a);
        assert_eq!(resumed.engine.snow_mode, 0);
    }
}
