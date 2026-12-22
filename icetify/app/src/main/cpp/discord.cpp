#define DISCORDPP_IMPLEMENTATION
#if __has_include("discordpp.h")
#include "discordpp.h"
#else
#include <discord_partner_sdk/discordpp.h>
#endif
#include <jni.h>
#include <memory>
#include <string>

// Every function here is called from the main thread.
static std::shared_ptr<discordpp::Client> client;
static std::string status = "Play a song to show it";

// Takes UTF-8 bytes: JNI's own string functions mangle emoji
static std::string text(JNIEnv *env, jbyteArray bytes) {
    std::string out(env->GetArrayLength(bytes), '\0');
    env->GetByteArrayRegion(bytes, 0, out.size(), reinterpret_cast<jbyte *>(out.data()));
    return out;
}

extern "C" JNIEXPORT void JNICALL
Java_com_icetify_Discord_nativeUpdate(JNIEnv *env, jobject, jlong app, jbyteArray title, jbyteArray artist,
                                      jbyteArray art, jlong start, jlong end) {
    if (!client) client = std::make_shared<discordpp::Client>();
    client->SetApplicationId(static_cast<uint64_t>(app));

    discordpp::Activity activity;
    activity.SetType(discordpp::ActivityTypes::Listening);
    activity.SetName("Icetify");
    activity.SetStatusDisplayType(discordpp::StatusDisplayTypes::Details);
    activity.SetDetails(text(env, title));
    activity.SetState(text(env, artist));
    std::string image = text(env, art);
    if (!image.empty()) {
        discordpp::ActivityAssets assets;
        assets.SetLargeImage(image);
        activity.SetAssets(assets);
    }
    if (end > start) {
        discordpp::ActivityTimestamps times;
        times.SetStart(static_cast<uint64_t>(start));
        times.SetEnd(static_cast<uint64_t>(end));
        activity.SetTimestamps(times);
    }
    client->UpdateRichPresence(activity, [](discordpp::ClientResult result) {
        status = result.Successful() ? "Showing on Discord" : result.Error();
    });
}

extern "C" JNIEXPORT void JNICALL
Java_com_icetify_Discord_nativeClear(JNIEnv *, jobject) {
    if (client) client->ClearRichPresence();
    status = "Nothing playing";
}

extern "C" JNIEXPORT void JNICALL
Java_com_icetify_Discord_nativeRun(JNIEnv *, jobject) { discordpp::RunCallbacks(); }

extern "C" JNIEXPORT jstring JNICALL
Java_com_icetify_Discord_nativeStatus(JNIEnv *env, jobject) { return env->NewStringUTF(status.c_str()); }
