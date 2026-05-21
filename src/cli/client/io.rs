use std::io::{self, BufRead, BufReader, Read, Write};

pub trait ReplIo {
    fn write_prompt(&mut self, prompt: &str) -> io::Result<()>;
    fn write_line(&mut self, line: &str) -> io::Result<()>;
    fn read_line(&mut self) -> io::Result<Option<String>>;
}

struct StreamReplIo<R, W> {
    reader: BufReader<R>,
    writer: W,
}

impl<R, W> StreamReplIo<R, W>
where
    R: Read,
    W: Write,
{
    fn new(reader: R, writer: W) -> Self {
        Self {
            reader: BufReader::new(reader),
            writer,
        }
    }
}

impl<R, W> ReplIo for StreamReplIo<R, W>
where
    R: Read,
    W: Write,
{
    fn write_prompt(&mut self, prompt: &str) -> io::Result<()> {
        self.writer.write_all(prompt.as_bytes())?;
        self.writer.flush()
    }

    fn write_line(&mut self, line: &str) -> io::Result<()> {
        self.writer.write_all(line.as_bytes())?;
        self.writer.write_all(b"\n")?;
        self.writer.flush()
    }

    fn read_line(&mut self) -> io::Result<Option<String>> {
        let mut line = String::new();
        let read_size = self.reader.read_line(&mut line)?;

        if read_size == 0 {
            return Ok(None);
        }

        if line.ends_with('\n') {
            line.pop();

            if line.ends_with('\r') {
                line.pop();
            }
        }

        Ok(Some(line))
    }
}

pub struct StdioReplIo {
    inner: StreamReplIo<io::Stdin, io::Stdout>,
}

impl StdioReplIo {
    pub fn new() -> Self {
        Self {
            inner: StreamReplIo::new(io::stdin(), io::stdout()),
        }
    }
}

impl Default for StdioReplIo {
    fn default() -> Self {
        Self::new()
    }
}

impl ReplIo for StdioReplIo {
    fn write_prompt(&mut self, prompt: &str) -> io::Result<()> {
        self.inner.write_prompt(prompt)
    }

    fn write_line(&mut self, line: &str) -> io::Result<()> {
        self.inner.write_line(line)
    }

    fn read_line(&mut self) -> io::Result<Option<String>> {
        self.inner.read_line()
    }
}
