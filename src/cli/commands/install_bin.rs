//! Install production executables while preventing development builds from replacing the launcher.
//! Cài executable production, chặn binary development ghi đè launcher.

use std::{env, fs, io};

use uuid::Uuid;

/// Install a production executable; refuse development builds before touching the bin directory.
/// Cài executable production; từ chối binary development trước khi đụng thư mục bin.
pub fn execute(force: bool) -> io::Result<()> {
    let source = env::current_exe()?.canonicalize()?;
    if cfg!(debug_assertions)
        || source
            .ancestors()
            .any(|path| path.file_name().is_some_and(|name| name == "target"))
    {
        return Err(io::Error::other(
            "Development builds stay in target/: run ./target/debug/forgerust; use the production installer to manage ~/.local/bin/forgerust",
        ));
    }
    let home = env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "HOME is not set"))?;
    let directory = std::path::PathBuf::from(home).join(".local/bin");
    fs::create_dir_all(&directory)?;
    let directory = directory.canonicalize()?;
    let destination = directory.join("forgerust");

    if source != destination {
        let temporary = directory.join(format!(".forgerust-{}.tmp", Uuid::new_v4()));
        let mut staged = fs::File::create_new(&temporary)?;
        let result = (|| {
            let mut executable = fs::File::open(&source)?;
            io::copy(&mut executable, &mut staged)?;
            staged.set_permissions(executable.metadata()?.permissions())?;
            staged.sync_all()?;
            drop(staged);
            if force {
                fs::rename(&temporary, &destination)
            } else {
                fs::hard_link(&temporary, &destination).map_err(|error| {
                    if error.kind() == io::ErrorKind::AlreadyExists {
                        io::Error::new(
                            error.kind(),
                            format!(
                                "{} already exists; use --force to replace it",
                                destination.display()
                            ),
                        )
                    } else {
                        error
                    }
                })
            }
        })();
        let cleanup = fs::remove_file(&temporary);
        result?;
        match cleanup {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }

    println!("Installed: {}", destination.display());
    let companion = source.with_file_name("forgerust-server");
    let installed_server = directory.join("forgerust-server");
    if companion.is_file() && companion != installed_server {
        install_companion(&companion, &installed_server, force)?;
        println!("Installed: {}", installed_server.display());
    }
    // Configuration belongs to the project and is never copied by binary installation.
    // Cấu hình thuộc dự án, không được copy khi cài binary.
    if !env::var_os("PATH").is_some_and(|path| {
        env::split_paths(&path).any(|entry| {
            entry == directory
                || entry
                    .canonicalize()
                    .as_ref()
                    .is_ok_and(|path| path == &directory)
        })
    }) {
        eprintln!("Add ~/.local/bin to PATH: export PATH=\"$HOME/.local/bin:$PATH\"");
    }
    Ok(())
}

/// Copy the built server through a temporary file so running installations remain intact.
/// Copy server đã build qua file tạm để không ghi đè trực tiếp binary đang chạy.
fn install_companion(
    source: &std::path::Path,
    destination: &std::path::Path,
    force: bool,
) -> io::Result<()> {
    let temporary = destination.with_file_name(format!(".forgerust-server-{}.tmp", Uuid::new_v4()));
    let result = (|| {
        let mut input = fs::File::open(source)?;
        let mut output = fs::File::create_new(&temporary)?;
        io::copy(&mut input, &mut output)?;
        output.set_permissions(input.metadata()?.permissions())?;
        output.sync_all()?;
        drop(output);
        if force {
            fs::rename(&temporary, destination)
        } else {
            fs::hard_link(&temporary, destination)
        }
    })();
    let cleanup = fs::remove_file(&temporary);
    result?;
    match cleanup {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}
