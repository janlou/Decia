#[tokio::main]
async fn main() {
    if !decia::platform::acquire_single_instance_lock("Decia_Application_Single_Instance_Mutex_v1") {
        eprintln!("Decia is already running in another process.");
        decia::platform::focus_existing_app_window();
        return;
    }
    decia::run_standalone().await;
}
