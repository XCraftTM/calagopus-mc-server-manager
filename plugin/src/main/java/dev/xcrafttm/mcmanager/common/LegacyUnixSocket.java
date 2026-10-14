package dev.xcrafttm.mcmanager.common;

import org.newsclub.net.unix.AFUNIXServerSocketChannel;
import org.newsclub.net.unix.AFUNIXSocketAddress;

import java.io.IOException;
import java.nio.channels.ServerSocketChannel;
import java.nio.file.Path;

/** Unix sockets through junixsocket, for Java versions before 16 (only loaded there). */
final class LegacyUnixSocket {
    private LegacyUnixSocket() {
    }

    @SuppressWarnings("unused") // called by name from BridgeServer
    static ServerSocketChannel open(Path path) throws IOException {
        AFUNIXServerSocketChannel server = AFUNIXServerSocketChannel.open();
        server.bind(AFUNIXSocketAddress.of(path.toFile()));
        return server;
    }
}
