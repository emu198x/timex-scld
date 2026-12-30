use emu198x_bus_sinclair_zx_spectrum::MemoryBus;
use emu198x_bus_sinclair_zx_spectrum::Ula;
use emu198x_bus_sinclair_zx_spectrum::timing::{self, FrameTiming};
use emu198x_sinclair_zx_spectrum_ula::{self as ula_engine, DELAY_TABLE_48K, FreeRun, UlaEngine};

mod snapshot;

/// Native TS2068 frame metadata, shared with the machine/runtime wiring.
/// TS2068 Technical Manual §2.1.8.2/3: 14.112 MHz crystal and 262 lines.
pub const TIMING_TS2068: FrameTiming = FrameTiming {
    master_hz: 14_112_000,
    cpu_divisor: 4,
    tstates_per_line: 224,
    halfcycles_per_line: 224 * 4,
    lines_per_frame: 262,
    halfcycles_per_frame: 224 * 4 * 262,
    tstates_per_frame: 224 * 262,
    first_border_line: 8,
    first_screen_line: 35,
    last_screen_line: 227,
    last_border_line: 254,
    first_screen_tstate: 24,
    screen_pixels_per_line: 256,
    left_border_tstate: 0,
    right_border_tstate: 176,
    contention_start_tstate: 14_336,
    contention_pattern: [6, 5, 4, 3, 2, 1, 0, 0],
    contention_phase: 0,
    contention_tstates_per_line: 128,
    interrupt_start_tstate: 0,
    interrupt_length_tstates: 32,
};

/// Timex SCLD — Semi-Custom Logic Device of the TC2048, TC2068 and TS2068.
///
/// Port $FF bits 0-2 select the video mode, bits 3-5 select mode-6 ink,
/// bit 6 disables interrupts and bit 7 selects the external memory source
/// interpreted by the owning machine. Documented video encodings are:
///
/// - 0: primary 256×192 bitmap with 8×8 attributes.
/// - 1: secondary 256×192 bitmap with 8×8 attributes.
/// - 2: primary bitmap with a separate attribute for each 8×1 cell.
/// - 6: 512×192, alternating primary/secondary eight-pixel columns, with
///   complementary ink/paper, bright/flash off and border fixed to paper.
///
/// Encodings 3, 4, 5 and 7 are reserved in the manufacturer mode table.
/// Their existing bit-decoder output is unqualified compatibility behaviour,
/// not evidence of four additional documented hardware modes. Source:
/// TS2068 Technical Manual Table 3.2.2-1 and §5.2.3 in the shared reference
/// library. The shared ULA engine renders the documented modes.
///
/// # Contention
///
/// The CPU clock stops high when the CPU addresses the 16K of RAM that holds the
/// display file while the video logic needs that RAM, and runs again once the
/// video access is done (TS2068 Technical Manual §2.1.8.2 and Table 2.1.8-1). A
/// port access is not an access to that RAM, so an active /IORQ is never held.
///
/// Two parts are not in the manual:
///
/// - In T1 of a port access no strobe is active yet, so the chip can only see the
///   address. A port address in the contended range is held there. This is an
///   inference.
/// - The manual doesn't say at which counts of a line a wait starts and ends.
///   Those are assumed from the Ferranti 6C001 (Chris Smith, *The ZX Spectrum
///   ULA*, ch. 18 p. 192), moved four pixels earlier because the SCLD's fetches
///   are modelled four pixels earlier.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct TimexScld {
    #[serde(with = "snapshot")]
    engine: UlaEngine,
    /// Port $FF value (video mode + hi-res colour + interrupt control).
    scld_reg: u8,
}

impl TimexScld {
    pub fn new() -> Self {
        Self {
            engine: UlaEngine::new_hires(&ula_engine::CONFIG_TIMEX_PAL),
            scld_reg: 0,
        }
    }

    /// Create with a specific ULA timing config (for TS2068 NTSC).
    pub fn with_config(config: &'static ula_engine::UlaConfig) -> Self {
        Self {
            engine: UlaEngine::new_hires(config),
            scld_reg: 0,
        }
    }

    /// Current video mode (bits 0-2 of port $FF).
    pub fn video_mode(&self) -> u8 {
        self.scld_reg & 0x07
    }

    /// Port $FF write (SCLD control register).
    pub fn write_ff(&mut self, val: u8) {
        self.scld_reg = val;
        self.engine.scld_mode = val & 0x07;
        self.engine.scld_hires_ink = (val >> 3) & 0x07;
    }

    /// Port $FF read.
    pub fn read_ff(&self) -> u8 {
        self.scld_reg
    }

    /// Reinstall the timing config after a snapshot restore.
    ///
    /// The saved engine state deserialises with the 48K fallback.
    /// The SCLD serves both the PAL TC2048/TC2068
    /// (`CONFIG_TIMEX_PAL`) and the NTSC TS2068 (`CONFIG_TS2068`), which have
    /// different frame geometry, so the caller — which knows the model —
    /// supplies the config. The hi-res framebuffer width is a serialised
    /// field and survives restore; only the config ref needs reattaching.
    pub fn reattach_config(&mut self, config: &'static ula_engine::UlaConfig) {
        self.engine.set_config(config);
    }
}

impl Default for TimexScld {
    fn default() -> Self {
        Self::new()
    }
}

impl TimexScld {
    /// Advances one half-cycle like [`Ula::tick`], but leaves its drawing
    /// owed. The clock, interrupt and contention are always up to date.
    ///
    /// Call [`Self::settle`] before anything changes screen memory, the border
    /// or port `$FF`; before anything reads the framebuffer or the floating
    /// bus; and before `end_frame` or saving a state.
    #[inline]
    pub fn tick_owing(
        &mut self,
        memory: &dyn MemoryBus,
        cpu_addr: u16,
        cpu_mreq: bool,
        cpu_iorq: bool,
        cpu_rfsh: bool,
        framebuffer: &mut [u8],
    ) {
        self.step::<true>(memory, cpu_addr, cpu_mreq, cpu_iorq, cpu_rfsh, framebuffer);
    }

    /// How long the CPU may run without [`Self::tick_owing`], as long as it
    /// stops at any port, and at a contended address while `contended` is set.
    #[inline]
    #[must_use]
    pub fn free_run(&self) -> FreeRun {
        // The last tick of a line already looks at the next one.
        self.engine.free_run(1)
    }

    /// Lets half-cycles from [`Self::free_run`] pass at once, leaving their
    /// drawing owed. The strobes are those before the CPU's last half-cycle.
    #[inline]
    pub fn pass_unheld(&mut self, half_cycles: u32, cpu_mreq: bool, cpu_iorq: bool) {
        self.engine.pass_unheld(half_cycles, cpu_mreq, cpu_iorq);
    }

    /// Draws everything left owed.
    #[inline]
    pub fn settle(&mut self, memory: &dyn MemoryBus, framebuffer: &mut [u8]) {
        self.engine.settle(memory, framebuffer);
    }

    #[inline]
    fn step<const OWING: bool>(
        &mut self,
        memory: &dyn MemoryBus,
        cpu_addr: u16,
        cpu_mreq: bool,
        cpu_iorq: bool,
        // The Timex SCLD shares the Ferranti DRAM design and likely
        // snows in standard mode, but its interaction with the SCLD
        // hi-res/hi-colour fetch paths is unverified, so snow is not
        // modelled here yet.
        _cpu_rfsh: bool,
        framebuffer: &mut [u8],
    ) {
        let e = &mut self.engine;
        let phase = (e.pixel as usize) & 0x0F;

        // The contention window, read before `tick_rendering` advances
        // the counter — sixteen whole fetch cycles from the boundary, not
        // the fetch window `e.video` opens four pixels in. See
        // `ula_engine::CONTENDED_PIXELS_PER_LINE`.
        let contend_window =
            e.scan < ula_engine::CONTENDED_LINES && e.pixel < ula_engine::CONTENDED_PIXELS_PER_LINE;

        if OWING {
            e.count_without_drawing();
        } else {
            e.tick_rendering(memory, framebuffer, None);
        }

        // When a wait can happen is an assumption: the TS2068 manual gives no
        // counts. This is the Ferranti 6C001's window, C2 or C3 high in the
        // display part of a line (Smith p. 192).
        //
        // The count is the one the coming edge belongs to, which on the Ferranti
        // is `pixel + 1`. The SCLD's fetches are at pixels 4, 6, 8 and 10 of the
        // cycle and the Ferranti's at 8, 10, 12 and 14, so its count is four more.
        const COUNT_LEAD: u16 = 4;
        let count = (phase + 1 + usize::from(COUNT_LEAD)) & 0x0f;

        // The 256 display counts therefore end before pixel 255, and those of the
        // next line begin before its pixel 0. `e.pixel` and `e.scan` have advanced
        // by now, so on the last tick of a line they are already in the next one.
        let in_display = if e.pixel == 0 {
            e.scan < ula_engine::CONTENDED_LINES
        } else {
            contend_window && e.pixel + COUNT_LEAD < ula_engine::CONTENDED_PIXELS_PER_LINE
        };

        // The clock stops high when the CPU addresses the display file's 16K while
        // the video logic needs it (TS2068 Technical Manual §2.1.8.2). A port
        // access doesn't use that RAM, so an active /IORQ is never held. In T1 of
        // a port access no strobe is active yet and only the address shows, so a
        // contended one is held there. That is an inference, not in the manual.
        //
        // The wait comes before the access has its /MREQ latched, as on the 6C001,
        // which latches it as the CPU clock rises (Smith Figure 18-15, p. 206).
        // Only a falling edge can be held, and on that tick `z80_mreq_prev` is
        // /MREQ as it was at the rising edge before it. The engine's own
        // `mreq_t23` is not used: it takes /MREQ at the falling edge, so one
        // access would cancel the wait of the next.
        let mreq_latched = e.z80_mreq_prev;

        let hold = in_display
            && DELAY_TABLE_48K[count]
            && e.gate_arms_this_halfcycle()
            && memory.is_contended(cpu_addr)
            && !mreq_latched
            && !cpu_iorq;
        e.cpu_clock = !hold;

        e.track_z80_clock(cpu_iorq, cpu_mreq, cpu_iorq && (cpu_addr & 1) == 0);
    }
}

impl Ula for TimexScld {
    fn tick(
        &mut self,
        memory: &dyn MemoryBus,
        cpu_addr: u16,
        cpu_mreq: bool,
        cpu_iorq: bool,
        cpu_rfsh: bool,
        framebuffer: &mut [u8],
    ) {
        self.step::<false>(memory, cpu_addr, cpu_mreq, cpu_iorq, cpu_rfsh, framebuffer);
    }

    fn cpu_clock_active(&self) -> bool {
        self.engine.cpu_clock
    }

    fn interrupt_active(&self) -> bool {
        // Bit 6 of SCLD register can disable interrupts
        if self.scld_reg & 0x40 != 0 {
            false
        } else {
            self.engine.int_active
        }
    }

    fn floating_bus(&self) -> u8 {
        if self.engine.idle {
            0xFF
        } else {
            self.engine.bus_data
        }
    }

    /// Bits 7 and 5 read 0. The TS2068 Technical Manual's port map marks
    /// them "Not Used (Set to 0)" on a read of `$FE` (§2.1.13.2, p. 50),
    /// where a Sinclair ULA leaves them high.
    fn read_fe(&self, port: u16, keyboard: &[u8; 8]) -> u8 {
        self.engine.read_fe(port, keyboard) & !0xA0
    }

    fn write_fe(&mut self, val: u8) {
        self.engine.write_fe(val);
    }

    fn frame_timing(&self) -> &FrameTiming {
        if self.engine.config().lines_per_frame == ula_engine::CONFIG_TS2068.lines_per_frame {
            &TIMING_TS2068
        } else {
            &timing::TIMING_48K
        }
    }

    fn end_frame(&mut self) {
        self.engine.end_frame();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selected_timing_metadata_matches_the_observed_counter_period() {
        for config in [&ula_engine::CONFIG_TIMEX_PAL, &ula_engine::CONFIG_TS2068] {
            let mut scld = TimexScld::with_config(config);
            let mut framebuffer = vec![0; timing::SCREEN_WIDTH_HIRES * timing::SCREEN_HEIGHT];
            let mut period = None;
            for ticks in 1..=448 * 313 {
                scld.tick(&ContendedMemory, 0, false, false, false, &mut framebuffer);
                if scld.engine.pixel == 0 && scld.engine.scan == 0 {
                    period = Some(ticks);
                    break;
                }
            }
            let period = period.expect("bounded hardware counter cycle");
            assert_eq!(
                period,
                usize::from(config.pixels_per_line) * usize::from(config.lines_per_frame)
            );
            assert_eq!(scld.frame_timing().halfcycles_per_frame, period as u32 * 2);
            assert_eq!(
                scld.frame_timing().lines_per_frame,
                config.lines_per_frame as u32
            );
        }
    }
    #[test]
    fn reattached_configuration_changes_metadata_without_resetting_the_register() {
        let mut scld = TimexScld::new();
        scld.write_ff(0x36);
        assert_eq!(scld.frame_timing().master_hz, 14_000_000);
        scld.reattach_config(&ula_engine::CONFIG_TS2068);
        assert_eq!(scld.frame_timing().master_hz, 14_112_000);
        assert_eq!(scld.frame_timing().halfcycles_per_frame, 224 * 4 * 262);
        assert_eq!(scld.read_ff(), 0x36);
        scld.reattach_config(&ula_engine::CONFIG_TIMEX_PAL);
        assert_eq!(scld.frame_timing().halfcycles_per_frame, 224 * 4 * 312);
        assert_eq!(scld.read_ff(), 0x36);
    }

    /// A read of `$FE` returns bits 7 and 5 as 0 (TS2068 Technical
    /// Manual §2.1.13.2), with the keyboard in bits 0-4 and the EAR bit
    /// in bit 6.
    #[test]
    fn port_fe_reads_bits_7_and_5_as_zero() {
        let scld = TimexScld::new();
        let released = [0xFF; 8];
        assert_eq!(scld.read_fe(0xFEFE, &released), 0x5F);

        let mut z_pressed = released;
        z_pressed[0] &= !0x02;
        assert_eq!(scld.read_fe(0xFEFE, &z_pressed), 0x5D);
    }

    /// The assumed wait covers counts 4 to 15 of each 16. The SCLD's count is
    /// five more than the pixel of the tick, so that is pixel -1 to 10, and the
    /// first wait of a line begins on the last pixel of the line before.
    #[test]
    fn a_contended_access_stalls_from_pixel_minus_1_to_10_of_each_cycle() {
        let stalled = |scan: u16| -> Vec<u16> {
            let mut fb = vec![0; timing::SCREEN_WIDTH_HIRES * timing::SCREEN_HEIGHT];
            (0..448)
                .filter(|&pixel| {
                    let mut scld = TimexScld::new();
                    scld.engine.scan = scan;
                    scld.engine.pixel = pixel;
                    scld.engine.z80_clock_high = false;
                    scld.tick(&ContendedMemory, 0x4000, false, false, false, &mut fb);
                    !scld.cpu_clock_active()
                })
                .collect()
        };
        let own_line = |pixel: &u16| *pixel < 251 && (*pixel + 5) % 16 >= 4;
        let display: Vec<u16> = (0..448).filter(own_line).collect();

        assert_eq!(stalled(311), [447], "the line before the display");
        assert_eq!(stalled(100), [display.clone(), vec![447]].concat());
        assert_eq!(stalled(191), display, "the last display line");
        assert_eq!(stalled(192), [], "the bottom border");
    }

    /// Only `$4000` to `$7FFF` is contended.
    struct DisplayRam;

    impl MemoryBus for DisplayRam {
        fn read(&self, _addr: u16) -> u8 {
            0
        }

        fn write(&mut self, _addr: u16, _value: u8) {}

        fn is_contended(&self, addr: u16) -> bool {
            (0x4000..0x8000).contains(&addr)
        }
    }

    /// /MREQ and /IORQ, true when active.
    type Strobes = (bool, bool);
    const NONE: Strobes = (false, false);
    const MREQ: Strobes = (true, false);
    const IORQ: Strobes = (false, true);

    /// The strobes after the rising and the falling edge of each T-state. /IORQ
    /// falls with the start of T2 and rises halfway through T3, after Tw.
    const PORT: [[Strobes; 2]; 4] = [[NONE, NONE], [IORQ, IORQ], [IORQ, IORQ], [IORQ, NONE]];
    const READ: [[Strobes; 2]; 3] = [[NONE, MREQ], [MREQ, MREQ], [MREQ, NONE]];

    /// The waits in each T-state, for eight arrivals one T-state apart.
    ///
    /// The wait covers pixels 63 to 74 on display line 100. For arrival 0, T1
    /// rises at pixel 62 and would fall at 63, so it can wait 12 pixels, or 6
    /// T-states. Each later arrival waits one less.
    fn waits_by_arrival(addr: u16, t_states: &[[Strobes; 2]]) -> Vec<Vec<u32>> {
        let mut fb = vec![0; timing::SCREEN_WIDTH_HIRES * timing::SCREEN_HEIGHT];
        (0..8)
            .map(|arrival| {
                let mut scld = TimexScld::new();
                scld.engine.scan = 100;
                scld.engine.pixel = 62 + 2 * arrival;
                let mut tick = |bus: u16, (mreq, iorq): Strobes| {
                    scld.tick(&DisplayRam, bus, mreq, iorq, false, &mut fb);
                    scld.cpu_clock_active()
                };
                let (mut bus, mut strobes) = (0, NONE);
                t_states
                    .iter()
                    .map(|&[after_rise, after_fall]| {
                        assert!(tick(bus, strobes), "a low clock is never held");
                        (bus, strobes) = (addr, after_rise);
                        let mut held = 0;
                        while !tick(bus, strobes) {
                            held += 1;
                            assert!(held < 32, "the clock was never released");
                        }
                        strobes = after_fall;
                        assert_eq!(held % 2, 0, "waits are whole T-states");
                        held / 2
                    })
                    .collect()
            })
            .collect()
    }

    /// The clock stops for a CPU access to the display RAM (TS2068 Technical
    /// Manual §2.1.8.2). The second read shows that the first doesn't cancel its
    /// wait: it starts 3 T-states after the first is released.
    #[test]
    fn each_contended_read_waits_in_t1() {
        let two_reads = [READ, READ].concat();
        assert_eq!(
            waits_by_arrival(0x4000, &two_reads),
            [
                [6, 0, 0, 5, 0, 0],
                [5, 0, 0, 5, 0, 0],
                [4, 0, 0, 5, 0, 0],
                [3, 0, 0, 5, 0, 0],
                [2, 0, 0, 5, 0, 0],
                [1, 0, 0, 5, 0, 0],
                [0, 0, 0, 5, 0, 0],
                [0, 0, 0, 4, 0, 0],
            ]
        );
        assert_eq!(waits_by_arrival(0x8000, &two_reads), [[0; 6]; 8]);
    }

    /// Before /IORQ falls, the address alone looks like a memory access, so T1
    /// waits. That much is an inference. A port access is not an access to the
    /// display RAM, so T2, Tw and T3 never wait (§2.1.8.2).
    const T1_ONLY: [[u32; 4]; 8] = [
        [6, 0, 0, 0],
        [5, 0, 0, 0],
        [4, 0, 0, 0],
        [3, 0, 0, 0],
        [2, 0, 0, 0],
        [1, 0, 0, 0],
        [0, 0, 0, 0],
        [0, 0, 0, 0],
    ];

    #[test]
    fn an_even_port_at_a_contended_address_waits_only_in_t1() {
        assert_eq!(waits_by_arrival(0x40FE, &PORT), T1_ONLY);
    }

    #[test]
    fn an_odd_port_at_a_contended_address_waits_only_in_t1() {
        assert_eq!(waits_by_arrival(0x40FF, &PORT), T1_ONLY);
    }

    #[test]
    fn an_even_port_at_an_uncontended_address_never_waits() {
        assert_eq!(waits_by_arrival(0x00FE, &PORT), [[0; 4]; 8]);
    }

    #[test]
    fn an_odd_port_at_an_uncontended_address_never_waits() {
        assert_eq!(waits_by_arrival(0x00FF, &PORT), [[0; 4]; 8]);
    }

    struct ContendedMemory;

    impl MemoryBus for ContendedMemory {
        fn read(&self, _addr: u16) -> u8 {
            0
        }

        fn write(&mut self, _addr: u16, _value: u8) {}

        fn is_contended(&self, _addr: u16) -> bool {
            true
        }
    }

    /// Committing an access must suppress contention that would
    /// otherwise fire — the `/MREQT23` term (Smith Chapter 18, pp.
    /// 192-193 and 197).
    ///
    /// Keying the gate off `MREQ` being inactive *right now* also matches
    /// the trailing T-state of a memory cycle, where the contended
    /// address is still on the bus, so every M-cycle past `M1` was
    /// charged a second full 8-T-state rotation. `M1` hid the fault: the
    /// cycle following its access is the refresh, whose address is
    /// uncontended, so single-M-cycle instructions measured exact while
    /// everything else drifted.
    ///
    /// Written as a differential rather than a fixed expectation. Two
    /// runs are driven from the same point with the same pin sequence
    /// except that one asserts `MREQ` to commit an access; the pixel
    /// counter advances whether or not the CPU clock is held, so the runs
    /// stay phase-aligned and are directly comparable. The test demands
    /// a tick where the committed run runs and the uncommitted run
    /// stalls. A gate without `MREQT23` produces identical traces —
    /// once `MREQ` is low again it has no memory of the access — so this
    /// cannot pass vacuously, and it does fail against the old gate.
    #[test]
    fn a_committed_access_suppresses_contention_that_would_otherwise_fire() {
        fn clock_trace(commit: bool) -> Vec<bool> {
            let mut ula = TimexScld::new();
            let mut fb = vec![0; timing::SCREEN_WIDTH * timing::SCREEN_HEIGHT];
            let tick = |ula: &mut _, mreq: bool, fb: &mut [u8]| {
                Ula::tick(ula, &ContendedMemory, 0x4000, mreq, false, false, fb);
            };

            // Into the contended window, then on to the free window that
            // releases the CPU — the delay table ends a stall, not MREQ.
            for _ in 0..256 {
                tick(&mut ula, false, &mut fb);
                if !ula.cpu_clock_active() {
                    break;
                }
            }
            for _ in 0..256 {
                tick(&mut ula, false, &mut fb);
                if ula.cpu_clock_active() {
                    break;
                }
            }

            // Optionally commit an access, then record what the gate does
            // once MREQ is low again in both runs.
            for _ in 0..3 {
                tick(&mut ula, commit, &mut fb);
            }
            (0..6)
                .map(|_| {
                    tick(&mut ula, false, &mut fb);
                    ula.cpu_clock_active()
                })
                .collect()
        }

        let committed = clock_trace(true);
        let uncommitted = clock_trace(false);

        assert!(
            uncommitted.iter().any(|running| !running),
            "the uncommitted run should stall, or the comparison proves nothing"
        );
        assert!(
            committed
                .iter()
                .zip(&uncommitted)
                .any(|(with, without)| *with && !*without),
            "committing an access did not suppress any contention: the \
             /MREQT23 term is missing, and the gate re-arms in the trailing \
             T-state, charging a second rotation to every M-cycle past M1\n\
             committed:   {committed:?}\n\
             uncommitted: {uncommitted:?}"
        );
    }
}
