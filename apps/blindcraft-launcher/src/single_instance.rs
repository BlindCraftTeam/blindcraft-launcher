//! One launcher at a time: the first copy listens on a local port; a second copy asks it to show
//! its window and exits.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::mpsc::Sender;
use std::time::Duration;

use blindcraft_native::log;
use blindcraft_ui::TrayCommand;

const PORT: u16 = 47_853;
const HELLO: &[u8] = b"blindcraft-launcher:show\n";

/// Claims the port, or asks the copy that has it to show itself. `Ok(None)` means another copy
/// is running and was asked to show.
pub fn claim() -> Result<Option<TcpListener>, String> {
    match TcpListener::bind((Ipv4Addr::LOCALHOST, PORT)) {
        Ok(listener) => Ok(Some(listener)),
        Err(_) => {
            let mut stream = TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, PORT).into(), Duration::from_secs(2)).map_err(|e| e.to_string())?;
            stream.write_all(HELLO).map_err(|e| e.to_string())?;
            Ok(None)
        }
    }
}

/// Claims the port without asking anyone to show: `Ok(None)` while another copy holds it.
pub fn try_claim() -> Result<Option<TcpListener>, String> {
    Ok(TcpListener::bind((Ipv4Addr::LOCALHOST, PORT)).ok())
}

/// Listens for later copies asking this one to show.
pub fn listen(listener: TcpListener, tx: Sender<TrayCommand>, wake: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let mut buf = [0u8; 64];
            let n = stream.read(&mut buf).unwrap_or(0);
            if &buf[..n] == HELLO {
                log::line("another copy was started; showing the window");
                let _ = tx.send(TrayCommand::Show);
                wake();
            }
        }
    });
}
