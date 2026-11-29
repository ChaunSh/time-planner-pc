using System.Security.Cryptography;
using Microsoft.Identity.Client;

namespace CoursePlanner.MailService;

internal static class TokenCacheHelper
{
    private static readonly string CachePath = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
        "CoursePlannerMail",
        "msal.cache");
    private static readonly object Sync = new();

    public static void EnablePersistence(ITokenCache tokenCache)
    {
        tokenCache.SetBeforeAccess(OnBeforeAccess);
        tokenCache.SetAfterAccess(OnAfterAccess);
    }

    private static void OnBeforeAccess(TokenCacheNotificationArgs args)
    {
        lock (Sync)
        {
            if (!File.Exists(CachePath))
            {
                return;
            }
            try
            {
                var encrypted = File.ReadAllBytes(CachePath);
                var clear = ProtectedData.Unprotect(encrypted, null, DataProtectionScope.CurrentUser);
                args.TokenCache.DeserializeMsalV3(clear);
            }
            catch (Exception)
            {
                // A corrupt or foreign cache must not prevent sign-in.
            }
        }
    }

    private static void OnAfterAccess(TokenCacheNotificationArgs args)
    {
        if (!args.HasStateChanged)
        {
            return;
        }
        lock (Sync)
        {
            try
            {
                Directory.CreateDirectory(Path.GetDirectoryName(CachePath)!);
                var clear = args.TokenCache.SerializeMsalV3();
                var encrypted = ProtectedData.Protect(clear, null, DataProtectionScope.CurrentUser);
                var temporary = CachePath + ".tmp";
                File.WriteAllBytes(temporary, encrypted);
                File.Move(temporary, CachePath, overwrite: true);
            }
            catch (Exception)
            {
                // Persistence failure degrades to in-memory tokens only.
            }
        }
    }
}
