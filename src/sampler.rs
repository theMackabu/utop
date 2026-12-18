use std::collections::HashMap;
use std::time::Instant;

use gpui::SharedString;
use sysinfo::{
    Gpus, MemoryRefreshKind, Networks, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind,
    Users,
};

#[derive(Clone)]
pub struct ProcRow {
    pub pid: u32,
    pub ppid: Option<u32>,
    pub name: SharedString,
    pub name_lower: SharedString,
    pub exe: SharedString,
    pub user: SharedString,
    pub mine: bool,
    pub system: bool,
    pub app: bool,
    pub cpu: f32,
    pub mem: u64,
    pub cpu_time_ms: u64,
    pub threads: u32,
    pub restricted: bool,
    pub disk_read: f32,
    pub disk_write: f32,
    pub net_down: f32,
    pub net_up: f32,
    pub gpu: f32,
    pub start_time: u64,
}

#[derive(Default, Clone, Copy)]
pub struct MemBreakdown {
    pub app: u64,
    pub wired: u64,
    pub compressed: u64,
    pub cached: u64,
}

#[derive(Default, Clone)]
pub struct GpuStat {
    pub name: SharedString,
    pub usage: f32,
    pub mem_used: Option<u64>,
}

#[derive(Default, Clone)]
pub struct Snapshot {
    pub gpu: Option<GpuStat>,
    pub rows: Vec<ProcRow>,
    pub cpu_total: f32,
    pub cores: Vec<f32>,
    pub mem_used: u64,
    pub mem_total: u64,
    pub mem: MemBreakdown,
    pub swap_used: u64,
    pub load: [f64; 3],
    pub threads: u64,
    pub net_down: f32,
    pub net_up: f32,
    pub disk_read: f32,
    pub disk_write: f32,
}

struct Cached {
    name: SharedString,
    name_lower: SharedString,
    exe: SharedString,
    app: bool,
    uid: Option<u32>,
    gpu_time: u64,
}

pub struct Sampler {
    sys: System,
    users: Users,
    networks: Networks,
    gpus: Option<Gpus>,
    user_names: HashMap<u32, SharedString>,
    cache: HashMap<u32, Cached>,
    my_uid: u32,
    last: Instant,
    gpu: crate::gpu::GpuReader,
    gpu_times: HashMap<u32, u64>,
    net: crate::net::NetMonitor,
    net_traffic: HashMap<u32, (u64, u64)>,
    tick: u32,
}

impl Sampler {
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            sys: System::new().map_err(|e| e.to_string())?,
            users: Users::new_with_refreshed_list().map_err(|e| e.to_string())?,
            networks: Networks::new_with_refreshed_list().map_err(|e| e.to_string())?,
            gpus: Gpus::new_with_refreshed_list().ok(),
            user_names: HashMap::new(),
            cache: HashMap::new(),
            my_uid: unsafe { libc::getuid() },
            last: Instant::now(),
            gpu: crate::gpu::GpuReader::new(),
            gpu_times: HashMap::new(),
            net: crate::net::NetMonitor::start(),
            net_traffic: HashMap::new(),
            tick: 0,
        })
    }

    pub fn sample(&mut self) -> Snapshot {
        let elapsed = self.last.elapsed().as_secs_f32().max(0.05);
        self.last = Instant::now();

        self.sys.refresh_cpu_usage();
        self.sys
            .refresh_memory_specifics(MemoryRefreshKind::everything());
        self.sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_cpu()
                .with_memory()
                .with_disk_usage()
                .with_user(UpdateKind::OnlyIfNotSet)
                .without_tasks(),
        );
        self.networks.refresh(true);
        self.gpu.read(&mut self.gpu_times);
        self.net.drain(&mut self.net_traffic);
        self.tick = self.tick.wrapping_add(1);

        let processes = self.sys.processes();
        self.cache
            .retain(|pid, _| processes.contains_key(&sysinfo::Pid::from_u32(*pid)));

        let mut rows = Vec::with_capacity(processes.len());
        let (mut threads_total, mut disk_read, mut disk_write) = (0u64, 0f32, 0f32);
        for (pid, p) in processes {
            let pid = pid.as_u32();
            let first_seen = !self.cache.contains_key(&pid);
            let cached = self.cache.entry(pid).or_insert_with(|| Cached {
                name: SharedString::default(),
                name_lower: SharedString::default(),
                exe: SharedString::default(),
                app: false,
                uid: None,
                gpu_time: 0,
            });
            if first_seen || pid.wrapping_add(self.tick) % 8 == 0 {
                let exe = exe_path(pid);
                if first_seen || (!exe.is_empty() && *exe != *cached.exe) {
                    let name = match exe.rsplit('/').next() {
                        Some(file) if !file.is_empty() => file.to_string(),
                        _ => p.name().to_string_lossy().into_owned(),
                    };
                    cached.app = exe.contains(".app/Contents/MacOS/")
                        && exe.matches(".app/").count() == 1
                        && !exe.starts_with("/System/Library/");
                    cached.name_lower = name.to_lowercase().into();
                    cached.name = name.into();
                    cached.exe = exe.into();
                }
            }

            let known_uid = cached.uid.or_else(|| p.user_id().map(|uid| **uid));
            let sys_parent = p.parent().map(|p| p.as_u32());
            let bsd = if known_uid.is_none() || sys_parent.is_none() {
                bsd_info(pid)
            } else {
                None
            };
            let uid = known_uid.or(bsd.map(|b| b.0));
            cached.uid = uid;
            let gpu_time = self.gpu_times.get(&pid).copied().unwrap_or(0);
            let gpu = if first_seen || gpu_time < cached.gpu_time {
                0.
            } else {
                (gpu_time - cached.gpu_time) as f32 / (elapsed * 1e9) * 100.
            };
            cached.gpu_time = gpu_time;
            let (name, name_lower, exe, app) = (
                cached.name.clone(),
                cached.name_lower.clone(),
                cached.exe.clone(),
                cached.app,
            );
            let user = match uid {
                Some(uid) => self
                    .user_names
                    .entry(uid)
                    .or_insert_with(|| {
                        self.users
                            .iter()
                            .find(|u| **u.id() == uid)
                            .map(|u| u.name().to_string())
                            .or_else(|| passwd_name(uid))
                            .unwrap_or_else(|| uid.to_string())
                            .into()
                    })
                    .clone(),
                None => SharedString::default(),
            };
            let threads = thread_count(pid);
            let disk = p.disk_usage();
            let row = ProcRow {
                pid,
                ppid: sys_parent.or(bsd.map(|b| b.1)),
                name,
                name_lower,
                exe,
                mine: uid == Some(self.my_uid),
                system: uid != Some(self.my_uid),
                app,
                user,
                cpu: p.cpu_usage(),
                mem: p.memory(),
                cpu_time_ms: p.accumulated_cpu_time(),
                threads,
                restricted: threads == 0,
                net_down: self.net_traffic.get(&pid).map_or(0., |t| t.0 as f32 / elapsed),
                net_up: self.net_traffic.get(&pid).map_or(0., |t| t.1 as f32 / elapsed),
                disk_read: if first_seen { 0. } else { disk.read_bytes as f32 / elapsed },
                disk_write: if first_seen { 0. } else { disk.written_bytes as f32 / elapsed },
                gpu,
                start_time: p.start_time(),
            };
            threads_total += threads as u64;
            disk_read += row.disk_read;
            disk_write += row.disk_write;
            rows.push(row);
        }

        let (mut down, mut up) = (0u64, 0u64);
        for (name, data) in self.networks.iter() {
            if !name.to_string_lossy().starts_with("lo") {
                down += data.received();
                up += data.transmitted();
            }
        }

        let load = System::load_average()
            .map(|l| [l.one, l.five, l.fifteen])
            .unwrap_or_default();

        let gpu = self.gpus.as_mut().and_then(|gpus| {
            gpus.refresh(true);
            gpus.iter()
                .max_by(|a, b| a.usage().unwrap_or(0.).total_cmp(&b.usage().unwrap_or(0.)))
                .map(|gpu| GpuStat {
                    name: gpu.model().unwrap_or("GPU").to_string().into(),
                    usage: gpu.usage().unwrap_or(0.),
                    mem_used: gpu.used_memory(),
                })
        });

        Snapshot {
            gpu,
            rows,
            cpu_total: self.sys.global_cpu_usage(),
            cores: self.sys.cpus().iter().map(|c| c.usage()).collect(),
            mem_used: self.sys.used_memory(),
            mem_total: self.sys.total_memory(),
            mem: mem_breakdown().unwrap_or_default(),
            swap_used: self.sys.used_swap(),
            load,
            threads: threads_total,
            net_down: down as f32 / elapsed,
            net_up: up as f32 / elapsed,
            disk_read,
            disk_write,
        }
    }
}

#[repr(C)]
struct ProcBsdShortInfo {
    pid: u32,
    ppid: u32,
    pgid: u32,
    status: u32,
    comm: [libc::c_char; 16],
    flags: u32,
    uid: libc::uid_t,
    gid: libc::gid_t,
    ruid: libc::uid_t,
    rgid: libc::gid_t,
    svuid: libc::uid_t,
    svgid: libc::gid_t,
    rfu: u32,
}
const PROC_PIDT_SHORTBSDINFO: libc::c_int = 13;

fn bsd_info(pid: u32) -> Option<(u32, u32)> {
    let mut info: ProcBsdShortInfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<ProcBsdShortInfo>() as libc::c_int;
    let written = unsafe {
        libc::proc_pidinfo(
            pid as libc::c_int,
            PROC_PIDT_SHORTBSDINFO,
            0,
            (&raw mut info).cast(),
            size,
        )
    };
    (written == size).then_some((info.uid, info.ppid))
}

fn exe_path(pid: u32) -> String {
    let mut buffer = [0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    let length = unsafe {
        libc::proc_pidpath(
            pid as libc::c_int,
            buffer.as_mut_ptr().cast(),
            buffer.len() as u32,
        )
    };
    if length <= 0 {
        return String::new();
    }
    String::from_utf8_lossy(&buffer[..length as usize]).into_owned()
}

fn passwd_name(uid: u32) -> Option<String> {
    let entry = unsafe { libc::getpwuid(uid) };
    if entry.is_null() {
        return None;
    }
    let name = unsafe { std::ffi::CStr::from_ptr((*entry).pw_name) };
    Some(name.to_string_lossy().into_owned())
}

fn thread_count(pid: u32) -> u32 {
    let mut info: libc::proc_taskinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<libc::proc_taskinfo>() as libc::c_int;
    let written = unsafe {
        libc::proc_pidinfo(
            pid as libc::c_int,
            libc::PROC_PIDTASKINFO,
            0,
            (&raw mut info).cast(),
            size,
        )
    };
    if written == size {
        info.pti_threadnum.max(0) as u32
    } else {
        0
    }
}

fn mem_breakdown() -> Option<MemBreakdown> {
    let mut stats: libc::vm_statistics64 = unsafe { std::mem::zeroed() };
    let mut count = (std::mem::size_of::<libc::vm_statistics64>()
        / std::mem::size_of::<libc::integer_t>()) as libc::mach_msg_type_number_t;
    #[allow(deprecated)]
    let result = unsafe {
        libc::host_statistics64(
            libc::mach_host_self(),
            libc::HOST_VM_INFO64,
            (&raw mut stats).cast(),
            &mut count,
        )
    };
    if result != 0 {
        return None;
    }
    let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) }.max(0) as u64;
    let pages = |n: u64| n * page;
    Some(MemBreakdown {
        app: pages((stats.internal_page_count as u64).saturating_sub(stats.purgeable_count as u64)),
        wired: pages(stats.wire_count as u64),
        compressed: pages(stats.compressor_page_count as u64),
        cached: pages(stats.external_page_count as u64 + stats.purgeable_count as u64),
    })
}

fn sysctl_string(name: &std::ffi::CStr) -> Option<String> {
    let mut len = 0usize;
    let null = std::ptr::null_mut();
    if unsafe { libc::sysctlbyname(name.as_ptr(), null, &mut len, null, 0) } != 0 || len == 0 {
        return None;
    }
    let mut buffer = vec![0u8; len];
    if unsafe { libc::sysctlbyname(name.as_ptr(), buffer.as_mut_ptr().cast(), &mut len, null, 0) }
        != 0
    {
        return None;
    }
    let text = std::ffi::CStr::from_bytes_until_nul(&buffer).ok()?;
    Some(text.to_string_lossy().into_owned())
}

pub fn system_info() -> Vec<(&'static str, SharedString)> {
    let mut info = Vec::new();
    if let Ok(os) = System::long_os_version() {
        info.push(("System", os.into()));
    }
    if let Some(chip) = sysctl_string(c"machdep.cpu.brand_string") {
        info.push(("Chip", chip.into()));
    }
    if let Some(model) = sysctl_string(c"hw.model") {
        info.push(("Model", model.into()));
    }
    info
}
