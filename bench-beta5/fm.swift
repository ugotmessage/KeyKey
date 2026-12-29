import Foundation
import FoundationModels

if #available(macOS 26, *) {
    let model = SystemLanguageModel.default
    print(model.availability, model.supportsLocale(Locale(identifier:"zh-Hant-TW")))
    guard model.isAvailable else {exit(1)}
    while let line = readLine() {
        let session = LanguageModelSession(model: model, instructions: "選出臺灣繁體中文語意較自然的一句，只回答 A 或 B。")
        let start = Date()
        do {
            let result = try await session.respond(to: line, options: GenerationOptions(sampling: .greedy, maximumResponseTokens: 8))
            print(result.content.trimmingCharacters(in:.whitespacesAndNewlines), Int(Date().timeIntervalSince(start)*1000))
        } catch { print("error",error) }
    }
}
