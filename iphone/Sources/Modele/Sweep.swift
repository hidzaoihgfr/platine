import Foundation

/// Parmi ces adresses, celles où quelqu'un répond à cette porte. Cent à la fois, et sans rien envoyer :
/// toute la maison en trois secondes, même sur un vieil iPhone.
func whoAnswers(_ hosts: [String], _ port: Int, wait: TimeInterval) -> [String] {
    var found: [String] = []
    for from in stride(from: 0, to: hosts.count, by: 100) {
        var asked: [(fd: Int32, host: String)] = []
        for h in hosts[from..<min(from + 100, hosts.count)] {
            guard let a = address(h), let fd = knock(a, port) else { continue }
            asked.append((fd, h))
        }
        let end = Date().addingTimeInterval(wait)
        while !asked.isEmpty, Date() < end {
            var p = asked.map { pollfd(fd: $0.fd, events: Int16(POLLOUT), revents: 0) }
            guard poll(&p, nfds_t(p.count), 60) > 0 else { continue }
            var still: [(fd: Int32, host: String)] = []
            for (i, a) in asked.enumerated() {
                if p[i].revents == 0 {
                    still.append(a)
                    continue
                }
                var trouble: Int32 = 0
                var size = socklen_t(MemoryLayout<Int32>.size)
                if getsockopt(a.fd, SOL_SOCKET, SO_ERROR, &trouble, &size) == 0, trouble == 0 { found.append(a.host) }
                close(a.fd)
            }
            asked = still
        }
        asked.forEach { close($0.fd) }
    }
    return found
}

/// Frappe à une porte, sans attendre la réponse.
private func knock(_ a: UInt32, _ port: Int) -> Int32? {
    #if canImport(Darwin)
    let fd = socket(AF_INET, SOCK_STREAM, 0)
    #else
    let fd = socket(AF_INET, Int32(SOCK_STREAM.rawValue), 0)
    #endif
    guard fd >= 0 else { return nil }
    _ = fcntl(fd, F_SETFL, fcntl(fd, F_GETFL) | O_NONBLOCK)
    var to = sockaddr_in()
    to.sin_family = sa_family_t(AF_INET)
    to.sin_port = in_port_t(UInt16(clamping: port).bigEndian)
    to.sin_addr.s_addr = a.bigEndian
    let r = withUnsafePointer(to: &to) {
        $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { connect(fd, $0, socklen_t(MemoryLayout<sockaddr_in>.size)) }
    }
    if r == 0 || errno == EINPROGRESS { return fd }
    close(fd)
    return nil
}
