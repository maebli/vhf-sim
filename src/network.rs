use crate::protocol::{Frame, Message, SIZE};
use std::collections::VecDeque;
use std::io::{self, ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream, ToSocketAddrs};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

const FRAMES_PER_TICK: usize = 12;

pub struct Connection {
    stream: TcpStream,
    input: Frame,
    received: usize,
    output: VecDeque<Frame>,
    written: usize,
}

impl Connection {
    fn new(stream: TcpStream) -> io::Result<Self> {
        stream.set_nonblocking(true)?;
        stream.set_nodelay(true)?;
        Ok(Self {
            stream,
            input: [0; SIZE],
            received: 0,
            output: VecDeque::new(),
            written: 0,
        })
    }

    pub fn dial(address: String) -> Receiver<io::Result<Self>> {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let result = (|| {
                let mut last = io::Error::new(ErrorKind::AddrNotAvailable, "No address found.");
                for addr in address.to_socket_addrs()?.take(8) {
                    match TcpStream::connect_timeout(&addr, Duration::from_secs(3)) {
                        Ok(stream) => return Self::new(stream),
                        Err(err) => last = err,
                    }
                }
                Err(last)
            })();
            let _ = tx.send(result);
        });
        rx
    }

    pub fn send(&mut self, frame: Frame) -> io::Result<()> {
        if self.output.len() >= 128 {
            return Err(io::Error::other("Send queue full."));
        }
        self.output.push_back(frame);
        Ok(())
    }

    pub fn pump(&mut self) -> io::Result<Vec<Frame>> {
        for _ in 0..FRAMES_PER_TICK {
            let Some(frame) = self.output.front() else {
                break;
            };
            match self.stream.write(&frame[self.written..]) {
                Ok(0) => return Err(ErrorKind::WriteZero.into()),
                Ok(n) => {
                    self.written += n;
                    if self.written == SIZE {
                        self.output.pop_front();
                        self.written = 0;
                    }
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            }
        }
        let mut incoming = Vec::new();
        for _ in 0..FRAMES_PER_TICK {
            match self.stream.read(&mut self.input[self.received..]) {
                Ok(0) if incoming.is_empty() => return Err(ErrorKind::UnexpectedEof.into()),
                Ok(0) => break,
                Ok(n) => {
                    self.received += n;
                    if self.received == SIZE {
                        incoming.push(self.input);
                        self.received = 0;
                    }
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            }
        }
        Ok(incoming)
    }
}

pub struct Peer {
    pub address: String,
    pub station: String,
    pub group: String,
    link: Connection,
}

pub struct Hub {
    listener: TcpListener,
    pub peers: Vec<Peer>,
}

impl Hub {
    pub fn start(address: &str) -> io::Result<Self> {
        let listener = TcpListener::bind(
            address
                .parse::<std::net::SocketAddr>()
                .map_err(|_| io::Error::other("Enter an IP address and port."))?,
        )?;
        listener.set_nonblocking(true)?;
        Ok(Self {
            listener,
            peers: Vec::new(),
        })
    }

    pub fn address(&self) -> String {
        self.listener
            .local_addr()
            .map(|addr| addr.to_string())
            .unwrap_or_default()
    }

    pub fn pump(&mut self) -> io::Result<()> {
        for _ in 0..8 {
            match self.listener.accept() {
                Ok((stream, addr)) if self.peers.len() < 32 => self.peers.push(Peer {
                    address: addr.to_string(),
                    station: String::new(),
                    group: String::new(),
                    link: Connection::new(stream)?,
                }),
                Ok(_) => (),
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            }
        }
        let mut traffic = Vec::new();
        self.peers.retain_mut(|peer| {
            let Ok(frames) = peer.link.pump() else {
                return false;
            };
            for frame in frames {
                match Message::decode(&frame) {
                    Some(Message::Presence(id, group)) => {
                        peer.station = id;
                        peer.group = group;
                    }
                    Some(Message::Call(_)) => traffic.push((peer.address.clone(), frame)),
                    None => return false,
                }
            }
            true
        });
        for (source, frame) in traffic {
            self.peers
                .retain_mut(|peer| peer.address == source || peer.link.send(frame).is_ok());
        }
        Ok(())
    }
}
