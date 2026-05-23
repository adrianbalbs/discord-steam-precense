use serde::{Deserialize, Serialize};
use std::{
    env,
    io::{Read, Write},
    os::unix::net::UnixStream,
    thread,
    time::Duration,
};

const CLIENT_ID: &str = "1507631752045133894";

#[derive(Serialize, Deserialize)]
struct Handshake {
    v: u32,
    client_id: String,
}

fn main() -> std::io::Result<()> {
    // Discord RPC resolves the IPC prefix in this order:
    // https://docs.discord.com/developers/topics/rpc
    let xdg_runtime_dir = env::var("XDG_RUNTIME_DIR")
        .or_else(|_| env::var("TMPDIR"))
        .or_else(|_| env::var("TEMP"))
        .or_else(|_| env::var("TMP"))
        .unwrap_or_else(|_| "tmp".to_string());

    // TODO: dont hardcode the number suffix, iterate 0..9 then throw an error if it cannot connect
    let mut stream = UnixStream::connect(format!("{xdg_runtime_dir}/discord-ipc-0"))?;

    let opcode: u32 = 0;
    let handshake = Handshake {
        v: 1,
        client_id: CLIENT_ID.to_string(),
    };

    let json_string = serde_json::to_string(&handshake)?;
    let json_len = json_string.len() as u32;

    let mut buf = Vec::new();
    buf.extend_from_slice(&opcode.to_le_bytes());
    buf.extend_from_slice(&json_len.to_le_bytes());
    buf.extend_from_slice(json_string.as_bytes());
    stream.write_all(&buf)?;

    // Read in the opcode and length of the body
    let mut header = [0u8; 8];
    stream.read_exact(&mut header)?;
    let resp_opcode = u32::from_le_bytes(header[0..4].try_into().unwrap());
    let resp_len = u32::from_le_bytes(header[4..8].try_into().unwrap());

    // Create buffer to hold the response body and read it in
    let mut body = vec![0u8; resp_len as usize];
    stream.read_exact(&mut body)?;
    println!(
        "opcode: {resp_opcode}, body: {}",
        String::from_utf8_lossy(&body)
    );

    // Main event loop
    loop {
        thread::sleep(Duration::from_secs(30));
    }
}
