use std::sync::mpsc::Sender;
use std::sync::{Mutex, OnceLock};

static SINK: OnceLock<Mutex<Option<Sender<String>>>> = OnceLock::new();

fn sink() -> &'static Mutex<Option<Sender<String>>> {
    SINK.get_or_init(|| Mutex::new(None))
}

pub fn set_sink(novo: Option<Sender<String>>) {
    if let Ok(mut guard) = sink().lock() {
        *guard = novo;
    }
}

pub fn emit(mensagem: String, erro: bool) {
    let enviado = {
        let Ok(guard) = sink().lock() else {
            return;
        };
        if let Some(tx) = guard.as_ref() {
            let _ = tx.send(mensagem.clone());
            true
        } else {
            false
        }
    };
    if !enviado {
        if erro {
            eprintln!("{mensagem}");
        } else {
            println!("{mensagem}");
        }
    }
}

#[macro_export]
macro_rules! logln {
    ($($arg:tt)*) => {
        $crate::logger::emit(format!($($arg)*), false)
    };
}

#[macro_export]
macro_rules! logerrln {
    ($($arg:tt)*) => {
        $crate::logger::emit(format!($($arg)*), true)
    };
}
