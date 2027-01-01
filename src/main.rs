use anyhow::Result;
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use std::{
    env::{self, var},
    fs::{self, ReadDir},
    io::{ErrorKind, Read, Write},
    os::unix::{fs::MetadataExt, net::UnixStream},
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

mod vdf;
use vdf::parse_vdf;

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

fn find_running_game(proc: &mut ReadDir, user_uid: u32) -> Option<String> {
    for path in proc
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .collect::<Vec<_>>()
    {
        if path.metadata().ok()?.uid() != user_uid {
            continue;
        }

        // games run under the reaper parent process
        if let Ok(contents) = fs::read_to_string(path.join("comm"))
            && contents.trim() == "reaper"
        {
            return path.file_name().map(|s| s.to_string_lossy().into_owned());
        }
    }
    None
}

fn get_steam_app_id_from_environ(environ: &[u8]) -> Option<String> {
    // env vars are null deliminated
    environ
        .split(|&b| b == 0)
        .find_map(|b| b.strip_prefix(b"SteamAppId="))
        .map(|app_id| String::from_utf8_lossy(app_id).into_owned())
}

/// All Steam library roots listed in libraryfolders.vdf.
fn library_paths(steam_root: &Path) -> Result<Vec<PathBuf>> {
    let contents = fs::read_to_string(steam_root.join("steamapps/libraryfolders.vdf"))?;
    let tree = parse_vdf(&contents)?;
    let folders = tree
        .get("libraryfolders")
        .ok_or_else(|| anyhow::anyhow!("libraryfolders.vdf has no libraryfolders block"))?;
    Ok(folders
        .as_map()
        .ok_or_else(|| anyhow::anyhow!("libraryfolders block is not a map"))?
        .values()
        .filter_map(|entry| entry.get("path").and_then(|path| path.as_str()))
        .map(PathBuf::from)
        .collect())
}

/// Looks up the game name from the appmanifest in whichever library has the app installed.
fn get_game_name(app_id: &str) -> Result<Option<String>> {
    let steam_root = PathBuf::from(env::var("HOME")?).join(".local/share/Steam");

    for library in library_paths(&steam_root)? {
        let manifest = library.join(format!("steamapps/appmanifest_{app_id}.acf"));
        let contents = match fs::read_to_string(&manifest) {
            Ok(contents) => contents,
            // not installed in this library, try the next one
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(e) => return Err(e.into()),
        };
        let tree = parse_vdf(&contents)?;
        return Ok(tree
            .get("AppState")
            .and_then(|state| state.get("name"))
            .and_then(|name| name.as_str())
            .map(String::from));
    }
    Ok(None)
}

fn main() -> Result<()> {
    // Discord RPC resolves the IPC prefix in this order:
    // https://docs.discord.com/developers/topics/rpc
    // let dir_prefix = env::var("XDG_RUNTIME_DIR")
    //     .or_else(|_| env::var("TMPDIR"))
    //     .or_else(|_| env::var("TEMP"))
    //     .or_else(|_| env::var("TMP"))
    //     .unwrap_or_else(|_| "tmp".to_string());
    //
    // let mut stream = (0..10)
    //     .find_map(|n| UnixStream::connect(format!("{dir_prefix}/discord-ipc-{n}")).ok())
    //     .ok_or_else(|| {
    //         std::io::Error::new(std::io::ErrorKind::NotFound, "no discord IPC socket found")
    //     })?;
    //
    // let client_id = env::var("CLIENT_ID")?;
    //
    // let opcode: u32 = 0;
    // let handshake = Handshake { v: 1, client_id };
    //
    // let json_string = serde_json::to_string(&handshake)?;
    // let json_len = json_string.len() as u32;
    //
    // let mut buf = Vec::new();
    // buf.extend_from_slice(&opcode.to_le_bytes());
    // buf.extend_from_slice(&json_len.to_le_bytes());
    // buf.extend_from_slice(json_string.as_bytes());
    // stream.write_all(&buf)?;
    //
    // // Read in the opcode and length of the body
    // let mut header = [0u8; 8];
    // stream.read_exact(&mut header)?;
    // let resp_opcode = u32::from_le_bytes(header[0..4].try_into().unwrap());
    // let resp_len = u32::from_le_bytes(header[4..8].try_into().unwrap());
    //
    // // Create buffer to hold the response body and read it in
    // let mut body = vec![0u8; resp_len as usize];
    // stream.read_exact(&mut body)?;
    // println!(
    //     "opcode: {resp_opcode}, body: {}",
    //     String::from_utf8_lossy(&body)
    // );
    //

    // Ready Or Not and Persona 4 Golden as mocked examples
    let _mock_ids = ["1144200", "1113000"];
    let _client = reqwest::blocking::Client::new();
    loop {
        // Read the current state of the proc folder
        let mut proc = fs::read_dir("/proc")?;
        // UID of the current user
        let user_uid = fs::metadata("/proc/self")?.uid();

        // Main event loop
        //
        if let Some(pid) = find_running_game(&mut proc, user_uid) {
            let environ = fs::read(format!("/proc/{pid}/environ"))?;

            // TODO: deal with unwrap
            let app_id = get_steam_app_id_from_environ(&environ).unwrap();
            let game_name = get_game_name(&app_id)?.unwrap();
            println!("{:?}", game_name);
        } else {
            println!("No running game found")
        }

        thread::sleep(Duration::from_secs(15));
    }
    // Ok(())
}

