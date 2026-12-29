// Experimental coordinator. Not linked to the production input target until accuracy gates pass.
import Foundation
import CryptoKit

@MainActor
final class LocalSemanticReranker {
    struct Proposal: Decodable {
        struct Candidate: Decodable { let text: String }
        let paths: [Candidate]
        let protected: Bool
        let ambiguous: Bool
        let mixed: Bool
        let margin: Double?
    }
    typealias Scores = @Sendable ([String]) throws -> [Double]
    private var model: Scores?
    private var epoch = 0
    private var serial = 0
    private var timer: DispatchSourceTimer?
    private var active = false
    private var cache: [SHA256.Digest: [Double]] = [:]
    private var order: [SHA256.Digest] = []
    private var idle: Task<Void,Never>?
    private let capacity: Int
    private let worker = DispatchQueue(label: "KeyKey.semantic", qos: .userInitiated)
    init(capacity: Int = 256) { self.capacity = max(1,min(256,capacity)) }
    var ready: Bool { model != nil }
    var count: Int { cache.count }
    func disable() {
        epoch += 1
        invalidate()
        model = nil
        cache.removeAll()
        order.removeAll()
        idle?.cancel()
        idle = nil
    }
    private func touch() {
        idle?.cancel()
        idle = Task { [weak self] in
            do { try await Task.sleep(nanoseconds: 600_000_000_000) } catch { return }
            self?.disable()
        }
    }
    func warm(_ load: @escaping @Sendable () throws -> Scores) {
        disable()
        let version = epoch
        worker.async { [weak self] in
            guard let scorer = try? load() else { return }
            DispatchQueue.main.async { [weak self] in
                guard let self, version == self.epoch else { return }
                self.model = scorer
                self.touch()
            }
        }
    }
    /// Caller keeps the Rust result by default. An invalidated request can never
    /// notify a newer composition. Never join the worker on the input thread.
    func invalidate() { serial += 1; timer?.cancel(); timer = nil }
    func request(_ p: Proposal, readings: String, completion: @escaping ([Double]?) -> Void) {
        invalidate()
        guard let scorer = model, !p.protected, p.ambiguous, (2...5).contains(p.paths.count),
              let margin = p.margin, margin.isFinite, margin < 1 || p.mixed else {
            completion(nil)
            return
        }
        touch()
        let texts = p.paths.map(\.text)
        guard let bytes = try? JSONEncoder().encode([readings] + texts) else { completion(nil); return }
        let key = SHA256.hash(data: bytes)
        if let hit = cache[key] {
            order.removeAll { $0 == key }
            order.append(key)
            completion(hit)
            return
        }
        guard !active else { completion(nil); return }
        active = true
        let request = serial
        let deadline = DispatchTime.now() + .milliseconds(30)
        let watchdog = DispatchSource.makeTimerSource(flags:.strict,queue:.main)
        timer = watchdog
        watchdog.schedule(deadline:deadline - .milliseconds(3),leeway:.nanoseconds(0))
        watchdog.setEventHandler { [weak self] in
            guard let self, request == self.serial else { return }
            self.invalidate()
            completion(nil)
        }
        watchdog.resume()
        worker.async { [weak self] in
            let scores = try? scorer(texts)
            DispatchQueue.main.async { [weak self] in
                guard let self else { return }
                self.active = false
                guard request == self.serial else { return }
                self.invalidate()
                guard DispatchTime.now() < deadline, let scores, scores.count == texts.count,
                      scores.allSatisfy(\.isFinite), let best = scores.max() else { completion(nil); return }
                let normalized = scores.map { max(-2,$0 - best) }
                if self.order.count == self.capacity { self.cache.removeValue(forKey:self.order.removeFirst()) }
                self.order.append(key)
                self.cache[key] = normalized
                completion(normalized)
            }
        }
    }
}
