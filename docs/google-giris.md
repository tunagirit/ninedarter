# Google ile girişi açmak

Düğme uygulamada hazır; sunucuda Google açılana kadar görünmez. Açmak için bir kez:

## 1. Google'da anahtar oluştur

1. https://console.cloud.google.com adresinde bir proje aç (adı `ninedarter` olabilir). Ücretsizdir, kart gerekmez.
2. **Google Auth Platform**'u aç, uygulama adına `ninedarter` yaz, e-postanı seç, kitle olarak **External** seç.
3. **Clients → Create client → Web application** seç.
   - **Authorized JavaScript origins:** `https://tunagirit.github.io`
   - **Authorized redirect URIs:** `https://hfbhaonenadlkxrkttjm.supabase.co/auth/v1/callback`
4. Çıkan **Client ID** ve **Client secret** açık kalsın.
5. **Audience → Publish app**'e bas. Basmazsan yalnız eklediğin deneme kullanıcıları girebilir.

## 2. Supabase'e yapıştır

1. https://supabase.com/dashboard/project/hfbhaonenadlkxrkttjm/auth/providers sayfasında **Google**'ı aç.
2. Client ID ve Client secret'ı yapıştır, etkinleştir, kaydet.

Client secret gizlidir: yalnız Supabase'e yazılır; bu depoya, sohbete ya da bir mesaja konmaz.

## Nasıl çalışır

- Sitede giriş aynı sekmede olur.
- Android ve bilgisayar uygulamasında tarayıcı açılır. `back.html` tek kullanımlık kodu uygulamaya geri verir; kod yalnız girişi başlatan uygulamada işe yarar (PKCE).
- İlk kez gelen oyuncu kullanıcı adını seçer.
- Google, giriş ekranında uygulama adının yanında `hfbhaonenadlkxrkttjm.supabase.co` adresini gösterebilir.
