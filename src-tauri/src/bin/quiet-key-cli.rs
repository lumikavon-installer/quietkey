use serde::Deserialize;
use serde_json::{json, Value};
#[cfg(unix)]
use std::os::unix::net::UnixStream;
use std::{
    env,
    io::{self, BufRead, BufReader, Read, Write},
    path::PathBuf,
    process::ExitCode,
    time::Duration,
};
#[cfg(windows)]
use uds_windows::UnixStream;

const HELP: &str =
    "quiet-key-cli [--data-dir DIR | --endpoint FILE] [--request JSON | --stdin] COMMAND [JSON]\n\
\nSend a command to the running quiet-key (密钥管家) application.\n\
  --data-dir DIR   Directory containing socket.json\n\
  --endpoint FILE  Path to socket.json\n\
  --request JSON   Request JSON (use - to read stdin)\n\
  --stdin          Read request JSON from stdin, recommended for secrets\n\
  -h, --help       Show this help\n\
\nWithout a request, the CLI sends JSON null. Results are JSON.\n\
Exit status: 0 for success or help, 1 for an application error, 2 for a CLI error.";
const MAX_REQUEST: usize = 1_048_576;
const MAX_RESPONSE: u64 = 64 * 1024 * 1024;

#[derive(Deserialize)]
struct Endpoint {
    path: PathBuf,
    token: String,
}

fn run() -> Result<bool, Box<dyn std::error::Error>> {
    let mut args = env::args_os().skip(1);
    let mut endpoint = None;
    let mut command = None;
    let mut request: Option<Value> = None;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("-h" | "--help") => {
                writeln!(io::stdout().lock(), "{HELP}")?;
                return Ok(true);
            }
            Some("--data-dir" | "--endpoint") => {
                if endpoint.is_some() {
                    return Err("Specify only one of --data-dir and --endpoint".into());
                }
                let value = PathBuf::from(args.next().ok_or("Missing endpoint path")?);
                endpoint = Some(if arg == "--data-dir" {
                    value.join("socket.json")
                } else {
                    value
                });
            }
            Some("--stdin" | "--request") => {
                if request.is_some() {
                    return Err("Specify only one request".into());
                }
                let input = if arg == "--stdin" {
                    read_stdin()?
                } else {
                    let value = args.next().ok_or("Missing JSON after --request")?;
                    if value == "-" {
                        read_stdin()?
                    } else {
                        value.into_string().map_err(|_| "Request must be UTF-8")?
                    }
                };
                request = Some(serde_json::from_str(&input)?);
            }
            Some(value) if value.starts_with('-') => {
                return Err(format!("Unknown option: {value}").into())
            }
            Some(value) if command.is_none() => command = Some(value.to_owned()),
            Some(value) if request.is_none() => request = Some(serde_json::from_str(value)?),
            _ => return Err("Unexpected argument or non-UTF-8 argument".into()),
        }
    }
    let command = command.ok_or("Missing command; use --help for usage")?;
    let endpoint = match endpoint {
        Some(path) => path,
        None => default_endpoint()?,
    };
    let endpoint: Endpoint = serde_json::from_reader(std::fs::File::open(endpoint)?)?;
    let mut payload = serde_json::to_vec(
        &json!({"token": endpoint.token, "command": command, "request": request.unwrap_or(Value::Null)}),
    )?;
    payload.push(b'\n');
    if payload.len() > MAX_REQUEST {
        return Err("Request exceeds 1 MiB".into());
    }
    let mut stream = UnixStream::connect(endpoint.path)?;
    // Manager sync operations can take up to 600 seconds.
    stream.set_read_timeout(Some(Duration::from_secs(620)))?;
    stream.set_write_timeout(Some(Duration::from_secs(120)))?;
    stream.write_all(&payload)?;
    let mut response = Vec::new();
    BufReader::new(stream)
        .take(MAX_RESPONSE + 1)
        .read_until(b'\n', &mut response)?;
    if response.len() as u64 > MAX_RESPONSE || response.last() != Some(&b'\n') {
        return Err("Incomplete or oversized response".into());
    }
    let response: Value = serde_json::from_slice(&response)?;
    let ok = response
        .get("ok")
        .and_then(Value::as_bool)
        .ok_or("Invalid response: missing boolean ok")?;
    writeln!(io::stdout().lock(), "{response}")?;
    Ok(ok)
}

fn read_stdin() -> Result<String, Box<dyn std::error::Error>> {
    let mut input = String::new();
    io::stdin()
        .take(MAX_REQUEST as u64 + 1)
        .read_to_string(&mut input)?;
    if input.len() > MAX_REQUEST {
        return Err("Request exceeds 1 MiB".into());
    }
    Ok(input)
}

fn default_endpoint() -> Result<PathBuf, Box<dyn std::error::Error>> {
    #[cfg(windows)]
    let base = env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is not set")?;
    #[cfg(not(windows))]
    let base = match env::var_os("XDG_DATA_HOME").filter(|s| !s.is_empty()) {
        Some(path) => path,
        None => PathBuf::from(env::var_os("HOME").ok_or("HOME is not set")?)
            .join(".local/share")
            .into_os_string(),
    };
    Ok(PathBuf::from(base).join("app.quietkey.recovered/socket.json"))
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!(
                "{}",
                json!({"ok": false, "error": {"code": "CLIENT", "message": error.to_string()}})
            );
            ExitCode::from(2)
        }
    }
}
