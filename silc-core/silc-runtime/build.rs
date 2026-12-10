//! Build script: compila sil-rt/*.c con flags deterministas.

fn main() {
    let target = std::env::var("TARGET").unwrap_or_default();

    let mut build = cc::Build::new();
    let mut files = vec![
        "../sil-rt/src/arena.c",
        "../sil-rt/src/arena_nvm.c",
        "../sil-rt/src/cap.c",
        "../sil-rt/src/channel.c",
        "../sil-rt/src/fiber.c",
        "../sil-rt/src/aio.c",
        "../sil-rt/src/ebpf.c",
        "../sil-rt/src/sil_servicio.c",
        "../sil-rt/src/sil_servicio_loop.c",
        "../sil-rt/src/sil_hmac.c",
    ];

    // sched_mn.c solo en POSIX (requiere pthreads + C11 atomics)
    if !target.contains("msvc") && !target.contains("windows") {
        files.push("../sil-rt/src/sched_mn.c");
    }

    build
        .files(files)
        .include("../sil-rt/include")
        .warnings(false);

    // io_uring y eBPF son opt-in: `SIL_IO_URING=1` / `SIL_EBPF=1` al compilar.
    // Requieren liburing-dev / libbpf-dev; sin ellas el runtime usa
    // pread/pwrite y stubs de eBPF, así el build no depende de headers extra.
    for (var, def) in [("SIL_IO_URING", "SIL_IO_URING"), ("SIL_EBPF", "SIL_EBPF")] {
        if std::env::var(var).is_ok() {
            build.define(def, None);
            println!("cargo:rerun-if-env-changed={var}");
        }
    }
    if target.contains("msvc") {
        build.flag("/O2").flag("/W0");
    } else {
        // `_GNU_SOURCE` antes de cualquier header: con -std=c99 (__STRICT_ANSI__)
        // glibc no declara sigset_t / AT_FDCWD / struct addrinfo, y liburing.h
        // (y getaddrinfo/clock_gettime en el resto de sil-rt) fallan al compilar.
        build
            .flag("-D_GNU_SOURCE")
            .flag("-std=c99")
            .flag("-O2")
            .flag("-Wall");
    }

    build.compile("sil_rt");

    println!("cargo:rerun-if-changed=../sil-rt/src/");
    println!("cargo:rerun-if-changed=../sil-rt/include/");
}
