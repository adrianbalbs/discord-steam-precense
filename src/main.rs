use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::{
    env::{self, var},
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

#[derive(Deserialize)]
struct RpcFrame {
    cmd: String,
    evt: Option<String>,
    data: serde_json::Value,
}

struct DiscordRpc {
    stream: UnixStream,
}

// impl DiscordRpc {
//     pub fn connect() -> Result<Self> {
//         // Discord RPC resolves the IPC prefix in this order:
//         // https://docs.discord.com/developers/topics/rpc
//         let ipc_prefix = env::var("XDG_RUNTIME_DIR")
//             .or_else(|_| env::var("TMPDIR"))
//             .or_else(|_| env::var("TEMP"))
//             .or_else(|_| env::var("TMP"))
//             .unwrap_or_else(|_| "tmp".to_string());
//
//         // Try to connect to the first ipc path we can find
//         let mut stream = (0..10)
//             .find_map(|n| UnixStream::connect(format!("{ipc_prefix}/discord-ipc-{n}")).ok())
//             .ok_or_else(|| anyhow::anyhow!("No discord IPC socket found"))?;
//
//         DiscordRpc::handshake(&mut stream)?;
//
//         Ok(Self { stream })
//     }
//
//     fn send_and_recv(&mut self, opcode: u32, payload: String) -> Result<()> {
//         let payload_len = payload.len() as u32;
//
//         let mut buf = vec![];
//         buf.extend_from_slice(&opcode.to_le_bytes());
//         buf.extend_from_slice(&payload_len.to_le_bytes());
//         buf.extend_from_slice(payload.as_bytes());
//         self.stream.write_all(&buf)?;
//
//         Ok(())
//     }
//
//     // fn recv(&mut self) -> Result<RpcFrame> {
//     //     let mut header = [0u8; 8];
//     //     stream.read_exact(&mut header)?;
//     //     let resp_opcode = u32::from_le_bytes(header[0..4].try_into().unwrap());
//     //     let resp_len = u32::from_le_bytes(header[4..8].try_into().unwrap());
//     //
//     // }
//
//     fn handshake(stream: &mut UnixStream) -> Result<()> {
//         let opcode: u32 = 0;
//         let handshake = Handshake {
//             v: 1,
//             client_id: CLIENT_ID.to_string(),
//         };
//
//         let json_string = serde_json::to_string(&handshake)?;
//         let json_len = json_string.len() as u32;
//
//         let mut buf = vec![];
//         buf.extend_from_slice(&opcode.to_le_bytes());
//         buf.extend_from_slice(&json_len.to_le_bytes());
//         buf.extend_from_slice(json_string.as_bytes());
//         stream.write_all(&buf)?;
//
//         // Read in the opcode and length of the body
//         let mut header = [0u8; 8];
//         stream.read_exact(&mut header)?;
//         let _resp_opcode = u32::from_le_bytes(header[0..4].try_into().unwrap());
//         let resp_len = u32::from_le_bytes(header[4..8].try_into().unwrap());
//
//         // Create buffer to hold the response body and read it in
//         let mut body = vec![0u8; resp_len as usize];
//         stream.read_exact(&mut body)?;
//         let response: RpcFrame = serde_json::from_str(&String::from_utf8_lossy(&body))?;
//         if let Some(e) = response.evt
//             && e == "ERROR"
//         {
//             return Err(anyhow::anyhow!("Lol"));
//         }
//         Ok(())
//     }
// }

fn main() -> Result<()> {
    // Discord RPC resolves the IPC prefix in this order:
    // https://docs.discord.com/developers/topics/rpc
    let dir_prefix = env::var("XDG_RUNTIME_DIR")
        .or_else(|_| env::var("TMPDIR"))
        .or_else(|_| env::var("TEMP"))
        .or_else(|_| env::var("TMP"))
        .unwrap_or_else(|_| "tmp".to_string());

    let mut stream = (0..10)
        .find_map(|n| UnixStream::connect(format!("{dir_prefix}/discord-ipc-{n}")).ok())
        .ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::NotFound, "no discord IPC socket found")
        })?;

    let client_id = env::var("CLIENT_ID")?;

    let opcode: u32 = 0;
    let handshake = Handshake { v: 1, client_id };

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
