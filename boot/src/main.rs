#![no_std]
#![no_main]

use core::{arch::asm, panic::PanicInfo};

use core::arch::global_asm;

use aarch64_cpu::asm;
use aarch64_cpu::registers::{ReadWriteable, SCTLR_EL1};

global_asm!(include_str!("./boot.s"));

#[unsafe(no_mangle)]
pub unsafe fn _start_rust() -> ! {
    unsafe {
        memory::mmu::enable_mmu();
        // branch to kernel's entrypoint
        asm!(
            // enable I-cache
            "ic iallu",
            "dsb sy",
            "isb",
            "mrs x0, sctlr_el1",
            "orr x0, x0, #(1 << 12)",
            "msr sctlr_el1, x0",
            "isb",
            // jump to kernel entry
            "ldr x0, =0xfffffffe00080000",
            "mov sp, x0",
            "ldr x0, =0xfffffffe00081000",
            "br x0",
        );
    }
    unreachable!();
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    loop {
        asm::wfe();
    }
}
