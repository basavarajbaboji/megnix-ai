use sysinfo::System;
use tauri::{AppHandle, Manager};
use tokio::time::{sleep, Duration};

#[tauri::command]
pub async fn get_system_telemetry() -> Result<serde_json::Value, String> {
    let mut sys = System::new_all();
    sys.refresh_all();

    // Refresh twice for CPU stats calculations
    tokio::time::sleep(Duration::from_millis(100)).await;
    sys.refresh_cpu_all();

    let cpu = sys.global_cpu_usage();
    let total_memory = sys.total_memory();
    let used_memory = sys.used_memory();
    let processes = sys.processes().len();

    Ok(serde_json::json!({
        "cpu_usage": cpu,
        "total_memory": total_memory,
        "used_memory": used_memory,
        "active_processes": processes,
        "engine": "DirectML / Native",
    }))
}

pub fn start_telemetry_loop(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut sys = System::new_all();
        loop {
            sleep(Duration::from_secs(2)).await;
            sys.refresh_all();

            let cpu = sys.global_cpu_usage();
            let used_memory = sys.used_memory();
            let processes = sys.processes().len();

            crate::event_bus::EVENT_BUS.publish(
                "system",
                crate::event_bus::EventData::SystemTelemetry {
                    cpu_utilization: cpu,
                    ram_used_bytes: used_memory,
                    active_processes: processes,
                },
            );
        }
    });
}
