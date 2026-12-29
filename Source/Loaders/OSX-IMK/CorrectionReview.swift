import Foundation
#if canImport(FoundationModels)
import FoundationModels

@available(macOS 26, *)
@Generable
enum CorrectionCause {
    case preceding
    case following
    case both
    case boundary
    case uncertain
}
#endif

// Keep only aggregate feedback. Never persist examples or feed generated text to IMK.
@objc(HHCorrectionReview)
final class CorrectionReview: NSObject {
    static let prefs = UserDefaults(suiteName: "io.github.ugotmessage.KeyKey.CorrectionReview")!
    static var busy = false

    static func example(_ snapshot: NSDictionary, index: Int, threshold: Int) -> String? {
        guard let words = snapshot["candidates"] as? [String],
              let spans = snapshot["candidate_spans"] as? [[String:Any]],
              words.count > 1, words.indices.contains(index), spans.indices.contains(index),
              let text = snapshot["composition"] as? String, text.count <= 10,
              let start = spans[index]["start"] as? Int, let size = spans[index]["span"] as? Int,
              start >= 0, size > 0, start + size <= text.count, words[index].count == size,
              text.count > size, let segments = snapshot["segments"] as? [[String:Any]],
              segments.allSatisfy({ ($0["text"] as? String)?.count == ($0["span"] as? Int) })
        else { return nil }
        let original = String(text.dropFirst(start).prefix(size))
        let selected = words[index]
        guard original != selected else { return nil }
        // Ordinal heuristic, not a calibrated probability. Count competing spans at this offset.
        let rivals = spans.filter { ($0["start"] as? Int) == start && ($0["span"] as? Int) == size }.count
        let aligned = segments.contains { ($0["start"] as? Int) == start && ($0["span"] as? Int) == size }
        let confidence = !aligned ? 25 : rivals > 2 ? 45 : rivals == 2 ? 65 : 90
        guard confidence < threshold, (text + selected).unicodeScalars.allSatisfy({
            (0x3400...0x9fff).contains($0.value) || (65...90).contains($0.value) || (97...122).contains($0.value)
        }) else { return nil }
        return "原組字「"+text+"」，使用者把「"+original+"」改選為「"+selected+"」，位置從第"+String(start+1)+"字開始。"
    }

    static func checked(_ label: String, _ snapshot: NSDictionary, _ index: Int) -> String {
        guard let spans = snapshot["candidate_spans"] as? [[String:Any]],
              spans.indices.contains(index), let start = spans[index]["start"] as? Int,
              let size = spans[index]["span"] as? Int,
              let text = snapshot["composition"] as? String,
              let segments = snapshot["segments"] as? [[String:Any]] else { return "uncertain" }
        // A model may hallucinate context even at the beginning of a sentence.
        if !segments.contains(where: { ($0["start"] as? Int) == start && ($0["span"] as? Int) == size }) {
            return "boundary"
        }
        if start == 0 && (label == "preceding" || label == "both") { return "uncertain" }
        if start + size == text.count && (label == "following" || label == "both") { return "uncertain" }
        return label
    }

    @objc(review:) static func review(_ info: NSDictionary) {
        #if canImport(FoundationModels)
        guard #available(macOS 26, *), Thread.isMainThread, !busy, prefs.bool(forKey:"enabled"),
              let snapshot = info["snapshot"] as? NSDictionary, let index = info["index"] as? Int,
              let prompt = example(snapshot,index:index,threshold:prefs.object(forKey:"threshold") as? Int ?? 70)
        else { return }
        let labels = ["preceding", "following", "both", "boundary", "uncertain"]
        let allowed = Dictionary(uniqueKeysWithValues: labels.map { ($0, checked($0,snapshot,index)) })
        busy = true
        Task.detached(priority: .utility) {
            var key = "unavailable"
            let model = SystemLanguageModel.default
            if model.isAvailable && model.supportsLocale(Locale(identifier:"zh-Hant-TW")) {
                do {
                    let session = LanguageModelSession(model:model, instructions:"分析臺灣注音選字錯誤。使用者改選必須保留，判斷最有助下次辨識的線索。preceding 表示前文，following 表示後文，both 表示前後文，boundary 表示斷詞，無法判斷時選 uncertain。")
                    let result = try await session.respond(to:prompt, generating:CorrectionCause.self,options:GenerationOptions(sampling:.greedy))
                    key = String(describing:result.content)
                } catch { key = "unavailable" }
            }
            let raw = key
            await MainActor.run {
                busy = false
                if prefs.bool(forKey:"enabled") {
                    let category = allowed[raw] ?? "unavailable"
                    prefs.set(category, forKey:"latest")
                    prefs.set(prefs.integer(forKey:category)+1,forKey:category)
                }
            }
        }
        #endif
    }
}
