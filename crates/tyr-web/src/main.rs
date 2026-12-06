use leptos::prelude::*;

fn main() {
    console_error();
    leptos::mount::mount_to_body(|| view! { <p>"tyr web UI"</p> });
}

fn console_error() {
    std::panic::set_hook(Box::new(|info| {
        web_sys::console::error_1(&info.to_string().into());
    }));
}
