use std::ffi::OsString;
use std::io::{self, Read, Write};
use std::path::PathBuf;

use clap::builder::{PossibleValuesParser, RangedU64ValueParser};
use clap::error::ErrorKind;
use clap::{Args, CommandFactory, Parser, Subcommand, ValueEnum};
use rcqr::helpers::RGB;
use rcqr::{Error, QRErrorCorrection, RCQR1, RCQR1Options, RCQR1Palette, Raster};

/// Generate and read RCQRs (QR codes with colored layers).
#[derive(Parser)]
#[command(
    name = "rcqr",
    subcommand_required = true,
    arg_required_else_help = true
)]
pub struct Arguments {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// generate an RCQR
    #[command(visible_alias = "g")]
    Generate(GenerateArguments),
    /// print the text of RCQRs and QR codes
    #[command(visible_alias = "r")]
    Read(FileArguments),
    /// show the contents of RCQRs and QR codes
    #[command(visible_alias = "i")]
    Inspect(FileArguments),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Format {
    Svg,
    Png,
}

/// The generate options. Those shared by every version come first; each
/// version's own options are flattened in from its own struct.
#[derive(Args)]
pub struct GenerateArguments {
    /// RCQR specification version (default: the latest)
    #[arg(short, long, value_name = "VERSION", value_parser = CLI::parse_spec)]
    pub spec: Option<u32>,
    /// the text to encode; read from standard input, without its last line break, if omitted or '-'
    #[arg(default_value = "-", hide_default_value = true)]
    pub text: String,
    /// image format (default: png if the output file ends in .png, otherwise svg)
    #[arg(short, long)]
    pub format: Option<Format>,
    /// file to write (default: standard output)
    #[arg(short, long, value_name = "FILE")]
    pub output: Option<PathBuf>,
    /// error correction level of the QR code
    #[arg(short, long, default_value = "M", value_parser = PossibleValuesParser::new(CLI::LEVELS.map(QRErrorCorrection::name)))]
    pub error_correction: String,
    /// QR code version, 1 to 40 (default: the smallest that fits)
    #[arg(long, value_name = "NUMBER", value_parser = RangedU64ValueParser::<usize>::new().range(1..=40))]
    pub qr_version: Option<usize>,
    /// width of the margin in modules
    #[arg(short, long, value_name = "MODULES", default_value_t = 4, value_parser = RangedU64ValueParser::<usize>::new().range(..=CLI::MAX_NUMBER))]
    pub quiet_zone: usize,
    /// size of a module in a png image (default: 8)
    #[arg(short, long, value_name = "PIXELS", value_parser = RangedU64ValueParser::<usize>::new().range(1..=CLI::MAX_NUMBER))]
    pub module_size: Option<usize>,
    #[command(flatten)]
    pub v1: V1GenerateArguments,
}

impl GenerateArguments {
    pub fn format(&self) -> Format {
        self.format.unwrap_or_else(|| {
            let name = self.output.as_ref().map(|path| path.to_string_lossy());
            match name {
                Some(name) if name.to_lowercase().ends_with(".png") => Format::Png,
                _ => Format::Svg,
            }
        })
    }
}

#[derive(Args)]
#[command(next_help_heading = "RCQR v1 options")]
pub struct V1GenerateArguments {
    /// named colors (default: dark)
    #[arg(short, long, value_parser = PossibleValuesParser::new(CLIVersion1::PALETTES.map(|(name, _)| name)))]
    pub palette: Option<String>,
    /// colors as six hexadecimal digits each, with or without #
    #[arg(long, num_args = 5, conflicts_with = "palette", value_parser = CLI::parse_color,
          value_names = ["FRONT", "BACKGROUND", "RED", "GREEN", "BLUE"])]
    pub colors: Option<Vec<RGB>>,
}

#[derive(Args)]
pub struct FileArguments {
    /// RCQR specification version (default: the latest)
    #[arg(short, long, value_name = "VERSION", value_parser = CLI::parse_spec)]
    pub spec: Option<u32>,
    /// PNG images; one is read from standard input if omitted or '-'
    #[arg(value_name = "FILE")]
    pub files: Vec<PathBuf>,
}

/// What the command line needs from one RCQR version.
///
/// The options shared by every version (--spec, --format, --output,
/// --error-correction, --qr-version, --quiet-zone, --module-size) belong to
/// CLI. A version adds only what is its own: its generate options (a struct
/// flattened into [`GenerateArguments`]), and the lines inspect prints for it.
pub trait CLIVersion: Sync {
    fn version(&self) -> u32;
    /// The command-line name of the first of this version's own generate
    /// options that `args` gives, if any.
    fn given_option(&self, args: &GenerateArguments) -> Option<&'static str>;
    /// The image of a symbol for `text`, and a warning about it if there is one.
    fn generate(
        &self,
        args: &GenerateArguments,
        text: &str,
    ) -> Result<(Vec<u8>, Option<&'static str>), Error>;
    /// The text of the symbol in an image.
    fn read(&self, raster: &Raster) -> Result<String, Error>;
    /// The (label, value) lines for the symbol in an image.
    fn describe(&self, raster: &Raster) -> Result<Vec<(&'static str, String)>, Error>;
}

pub struct CLIVersion1;

impl CLIVersion1 {
    const PALETTES: [(&'static str, RCQR1Palette); 3] = [
        ("dark", RCQR1Palette::DARK),
        ("light", RCQR1Palette::LIGHT),
        ("vivid", RCQR1Palette::VIVID),
    ];

    fn palette(args: &V1GenerateArguments) -> Result<RCQR1Palette, Error> {
        if let Some(colors) = &args.colors {
            // clap takes exactly five.
            let &[front, background, red, green, blue] = colors.as_slice() else {
                return Err(Error::Palette);
            };
            return RCQR1Palette::new(front, background, [red, green, blue]);
        }
        Ok(Self::PALETTES
            .into_iter()
            .find(|(name, _)| Some(*name) == args.palette.as_deref())
            .map_or(RCQR1Palette::DARK, |(_, palette)| palette))
    }
}

impl CLIVersion for CLIVersion1 {
    fn version(&self) -> u32 {
        RCQR1::VERSION
    }

    fn given_option(&self, args: &GenerateArguments) -> Option<&'static str> {
        if args.v1.palette.is_some() {
            Some("-p/--palette")
        } else if args.v1.colors.is_some() {
            Some("--colors")
        } else {
            None
        }
    }

    fn generate(
        &self,
        args: &GenerateArguments,
        text: &str,
    ) -> Result<(Vec<u8>, Option<&'static str>), Error> {
        let palette = Self::palette(&args.v1)?;
        let options = RCQR1Options {
            palette,
            // clap accepts only the names of the levels.
            error_correction: CLI::LEVELS
                .into_iter()
                .find(|level| level.name() == args.error_correction)
                .unwrap_or(QRErrorCorrection::M),
            version: args.qr_version,
            mask: None,
        };
        let symbol = RCQR1::from_text_with(text, &options)?;
        let image = match args.format() {
            Format::Png => symbol
                .to_raster(
                    args.module_size.unwrap_or(RCQR1::DEFAULT_MODULE_SIZE),
                    args.quiet_zone,
                )?
                .to_png()?,
            Format::Svg => symbol.to_svg(args.quiet_zone).into_bytes(),
        };
        let warning = (!palette.compatible())
            .then_some("the contrast of these colors is too low for some QR code readers");
        Ok((image, warning))
    }

    fn read(&self, raster: &Raster) -> Result<String, Error> {
        RCQR1::read(raster)?.text()
    }

    fn describe(&self, raster: &Raster) -> Result<Vec<(&'static str, String)>, Error> {
        let reading = RCQR1::read(raster)?;
        let code = reading.code();
        let size = code.size();
        // A symbol that was read is shown even if its text does not decode.
        let text = match reading.text() {
            Ok(text) => CLI::printable(&text),
            Err(e) => {
                let data: String = code.data().iter().map(|b| format!("{b:02x}")).collect();
                format!("{e} ({data})")
            }
        };
        let layers = if reading.layered() {
            "read"
        } else {
            "not read"
        };
        Ok(vec![
            ("Layers", layers.to_owned()),
            ("QR version", format!("{} ({size}x{size})", code.version())),
            ("Correction", code.error_correction().name().to_owned()),
            ("Mask", code.mask().to_string()),
            (
                "Restored",
                format!("{} of {} modules", reading.restored(), size * size),
            ),
            ("Text", text),
        ])
    }
}

// CLI, not Cli: acronyms are written in capitals throughout the project.
#[allow(clippy::upper_case_acronyms)]
pub struct CLI;

impl CLI {
    /// Every supported version, oldest first. The last one is the default.
    pub const VERSIONS: &'static [&'static dyn CLIVersion] = &[&CLIVersion1];
    pub const LEVELS: [QRErrorCorrection; 4] = QRErrorCorrection::ALL;
    pub const LABEL_WIDTH: usize = 13;
    pub const MAX_NUMBER: u64 = 999_999_999;

    pub fn latest() -> &'static dyn CLIVersion {
        Self::VERSIONS[Self::VERSIONS.len() - 1]
    }

    pub fn version(number: Option<u32>) -> Option<&'static dyn CLIVersion> {
        match number {
            None => Some(Self::latest()),
            Some(number) => Self::VERSIONS
                .iter()
                .copied()
                .find(|v| v.version() == number),
        }
    }

    pub fn parse_spec(text: &str) -> Result<u32, String> {
        let available: Vec<String> = Self::VERSIONS
            .iter()
            .map(|v| v.version().to_string())
            .collect();
        text.parse::<u32>()
            .ok()
            .filter(|&number| Self::version(Some(number)).is_some())
            .ok_or_else(|| {
                format!(
                    "invalid choice: {text:?} (choose from {})",
                    available.join(", ")
                )
            })
    }

    pub fn parse_color(text: &str) -> Result<RGB, String> {
        let digits = text.strip_prefix('#').unwrap_or(text);
        if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(format!("invalid color: {text:?}"));
        }
        let value = u32::from_str_radix(digits, 16).map_err(|e| e.to_string())?;
        let [_, r, g, b] = value.to_be_bytes();
        Ok([r, g, b])
    }

    /// `text` with control characters escaped, so that a symbol cannot send any to the terminal.
    pub fn printable(text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        for c in text.chars() {
            if c.is_control() {
                out.push_str(&format!("\\x{:02x}", u32::from(c)));
            } else {
                out.push(c);
            }
        }
        out
    }

    /// Why the generate options do not fit together, or `None` if they do.
    pub fn check_generate(version: &dyn CLIVersion, args: &GenerateArguments) -> Option<String> {
        if args.module_size.is_some() && args.format() != Format::Png {
            return Some("-m/--module-size is only for png images".to_owned());
        }
        Self::VERSIONS
            .iter()
            .filter(|other| other.version() != version.version())
            .find_map(|other| other.given_option(args))
            .map(|option| format!("{option} is not available in RCQR v{}", version.version()))
    }

    pub fn generate(
        version: &dyn CLIVersion,
        args: &GenerateArguments,
        stdin: &mut impl Read,
        out: &mut impl Write,
        err: &mut impl Write,
    ) -> io::Result<u8> {
        let input;
        let text = if args.text == "-" {
            let mut data = Vec::new();
            stdin.read_to_end(&mut data)?;
            let Ok(data) = String::from_utf8(data) else {
                writeln!(err, "rcqr: standard input is not UTF-8")?;
                return Ok(1);
            };
            input = data;
            match input.strip_suffix('\n') {
                Some(line) => line.strip_suffix('\r').unwrap_or(line),
                None => &input,
            }
        } else {
            &args.text
        };
        let (image, warning) = match version.generate(args, text) {
            Ok(result) => result,
            Err(e) => {
                writeln!(err, "rcqr: {e}")?;
                return Ok(1);
            }
        };
        if let Some(warning) = warning {
            writeln!(err, "rcqr: warning: {warning}")?;
        }
        match &args.output {
            None => out.write_all(&image)?,
            Some(path) => {
                if std::fs::write(path, &image).is_err() {
                    writeln!(err, "rcqr: {}: cannot write the file", path.display())?;
                    return Ok(1);
                }
            }
        }
        Ok(0)
    }

    /// Calls `each` with every image in `files` and returns the exit status:
    /// 1 if one cannot be read or `each` fails, both of which are reported.
    fn each_raster(
        files: &[PathBuf],
        stdin: &mut impl Read,
        out: &mut impl Write,
        err: &mut impl Write,
        separate: bool,
        each: impl Fn(&Raster) -> Result<String, Error>,
    ) -> io::Result<u8> {
        let standard_input = [PathBuf::from("-")];
        let files = if files.is_empty() {
            &standard_input
        } else {
            files
        };
        let mut status = 0;
        for (i, path) in files.iter().enumerate() {
            if separate && i > 0 {
                writeln!(out)?;
            }
            let data = if path.as_os_str() == "-" {
                let mut data = Vec::new();
                stdin.read_to_end(&mut data).map(|_| data)
            } else {
                std::fs::read(path)
            };
            let result = match &data {
                Ok(data) => Raster::from_png(data)
                    .and_then(|raster| each(&raster))
                    .map_err(|e| e.to_string()),
                Err(_) => Err("cannot read the file".to_owned()),
            };
            match result {
                Ok(text) => writeln!(out, "{text}")?,
                Err(problem) => {
                    writeln!(err, "rcqr: {}: {problem}", path.display())?;
                    status = 1;
                }
            }
        }
        Ok(status)
    }

    /// The lines inspect prints for one image.
    pub fn description(version: &dyn CLIVersion, raster: &Raster) -> Result<String, Error> {
        let mut lines = vec![("Version", version.version().to_string())];
        lines.extend(version.describe(raster)?);
        let lines: Vec<String> = lines
            .into_iter()
            .map(|(label, value)| {
                let label = format!("{label}:");
                format!("{label:<width$}{value}", width = Self::LABEL_WIDTH)
            })
            .collect();
        Ok(lines.join("\n"))
    }

    /// Reports a usage error the way clap does for `subcommand`.
    fn usage_error(subcommand: &str, message: String, err: &mut impl Write) -> u8 {
        let mut command = Arguments::command();
        let text = match command.find_subcommand_mut(subcommand) {
            Some(command) => command
                .error(ErrorKind::ArgumentConflict, message)
                .render()
                .to_string(),
            None => format!("error: {message}\n"),
        };
        let _ = write!(err, "{text}");
        2
    }

    /// Runs the command line with `args` (without the program name) and returns the exit status:
    /// 0 on success, 1 if any operation failed, 2 for a malformed command line.
    pub fn run(
        args: impl IntoIterator<Item = OsString>,
        stdin: &mut impl Read,
        out: &mut impl Write,
        err: &mut impl Write,
    ) -> u8 {
        let program = OsString::from("rcqr");
        let parsed = match Arguments::try_parse_from(std::iter::once(program).chain(args)) {
            Ok(parsed) => parsed,
            Err(e) => {
                let status = u8::try_from(e.exit_code()).unwrap_or(2);
                let text = e.render().to_string();
                let _ = if status == 0 {
                    write!(out, "{text}")
                } else {
                    write!(err, "{text}")
                };
                return status;
            }
        };
        // parse_spec has accepted only registered versions.
        let version = |spec| Self::version(spec).unwrap_or(Self::latest());
        let result = match parsed.command {
            Command::Generate(args) => {
                let version = version(args.spec);
                if let Some(problem) = Self::check_generate(version, &args) {
                    return Self::usage_error("generate", problem, err);
                }
                Self::generate(version, &args, stdin, out, err)
            }
            Command::Read(args) => {
                let version = version(args.spec);
                Self::each_raster(&args.files, stdin, out, err, false, |r| version.read(r))
            }
            Command::Inspect(args) => {
                let version = version(args.spec);
                Self::each_raster(&args.files, stdin, out, err, true, |r| {
                    Self::description(version, r)
                })
            }
        };
        // A closed pipe or an unwritable stream is a failure, but not worth a message.
        result.unwrap_or(1)
    }
}
