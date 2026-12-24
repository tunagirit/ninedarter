-- ninedarter — Supabase schema (v1.0.1 … v1.2.7)
-- Supabase Dashboard → SQL Editor → New query → bu dosyanın tamamını yapıştırıp "Run".
-- Safe to run more than once.

-- ---------- Profiles ----------
create table if not exists public.profiles (
  id uuid primary key references auth.users (id) on delete cascade,
  username text not null,
  avatar_url text,
  stats jsonb not null default '{}'::jsonb,
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now(),
  constraint username_format check (username ~ '^[A-Za-z0-9_.]{3,20}$')
);
create unique index if not exists profiles_username_lower on public.profiles (lower(username));
alter table public.profiles enable row level security;

drop policy if exists "profiles readable by signed-in users" on public.profiles;
create policy "profiles readable by signed-in users" on public.profiles for select to authenticated using (true);
drop policy if exists "users update own profile" on public.profiles;
create policy "users update own profile" on public.profiles for update to authenticated using (id = auth.uid()) with check (id = auth.uid());

-- Create the profile row automatically on sign-up (username comes from sign-up metadata)
create or replace function public.handle_new_user() returns trigger
language plpgsql security definer set search_path = public as $$
begin
  insert into public.profiles (id, username)
  values (new.id, coalesce(new.raw_user_meta_data ->> 'username', 'player_' || substr(new.id::text, 1, 8)));
  return new;
end $$;
drop trigger if exists on_auth_user_created on auth.users;
create trigger on_auth_user_created after insert on auth.users for each row execute function public.handle_new_user();

-- Username availability check usable before sign-up (does not expose any profile data)
create or replace function public.username_available(u text) returns boolean
language sql security definer set search_path = public stable as $$
  select not exists (select 1 from public.profiles where lower(username) = lower(u));
$$;
grant execute on function public.username_available(text) to anon, authenticated;

-- ---------- Friendships ----------
create table if not exists public.friendships (
  id bigint generated always as identity primary key,
  requester uuid not null references public.profiles (id) on delete cascade,
  addressee uuid not null references public.profiles (id) on delete cascade,
  status text not null default 'pending' check (status in ('pending', 'accepted')),
  created_at timestamptz not null default now(),
  constraint no_self_friend check (requester <> addressee)
);
create unique index if not exists friendships_pair on public.friendships (least(requester, addressee), greatest(requester, addressee));
alter table public.friendships enable row level security;

drop policy if exists "see own friendships" on public.friendships;
create policy "see own friendships" on public.friendships for select to authenticated using (auth.uid() in (requester, addressee));
drop policy if exists "send requests" on public.friendships;
create policy "send requests" on public.friendships for insert to authenticated with check (requester = auth.uid() and status = 'pending');
drop policy if exists "accept requests" on public.friendships;
create policy "accept requests" on public.friendships for update to authenticated using (addressee = auth.uid()) with check (addressee = auth.uid());
drop policy if exists "remove friendships" on public.friendships;
create policy "remove friendships" on public.friendships for delete to authenticated using (auth.uid() in (requester, addressee));

-- ---------- Matches ----------
create table if not exists public.matches (
  id text primary key,
  owner uuid not null default auth.uid() references public.profiles (id) on delete cascade,
  participants uuid[] not null default '{}',
  type text not null,
  data jsonb not null,
  played_at timestamptz not null default now()
);
create index if not exists matches_participants on public.matches using gin (participants);
alter table public.matches enable row level security;

drop policy if exists "read matches I own or played" on public.matches;
create policy "read matches I own or played" on public.matches for select to authenticated using (owner = auth.uid() or auth.uid() = any (participants));
drop policy if exists "insert own matches" on public.matches;
create policy "insert own matches" on public.matches for insert to authenticated with check (owner = auth.uid());
drop policy if exists "update own matches" on public.matches;
create policy "update own matches" on public.matches for update to authenticated using (owner = auth.uid()) with check (owner = auth.uid());
drop policy if exists "delete own matches" on public.matches;
create policy "delete own matches" on public.matches for delete to authenticated using (owner = auth.uid());

-- ---------- Avatar storage ----------
insert into storage.buckets (id, name, public) values ('avatars', 'avatars', true) on conflict (id) do nothing;
drop policy if exists "avatar upload own folder" on storage.objects;
create policy "avatar upload own folder" on storage.objects for insert to authenticated with check (bucket_id = 'avatars' and (storage.foldername(name))[1] = auth.uid()::text);
drop policy if exists "avatar update own folder" on storage.objects;
create policy "avatar update own folder" on storage.objects for update to authenticated using (bucket_id = 'avatars' and (storage.foldername(name))[1] = auth.uid()::text);
drop policy if exists "avatar delete own folder" on storage.objects;
create policy "avatar delete own folder" on storage.objects for delete to authenticated using (bucket_id = 'avatars' and (storage.foldername(name))[1] = auth.uid()::text);

-- ---------- v1.0.3: display names, friendship date, messages ----------
alter table public.profiles add column if not exists display_name text;
alter table public.profiles drop constraint if exists display_name_len;
alter table public.profiles add constraint display_name_len check (display_name is null or char_length(display_name) between 1 and 24);

create or replace function public.handle_new_user() returns trigger
language plpgsql security definer set search_path = public as $$
begin
  insert into public.profiles (id, username, display_name)
  values (new.id,
          coalesce(new.raw_user_meta_data ->> 'username', 'player_' || substr(new.id::text, 1, 8)),
          nullif(left(trim(coalesce(new.raw_user_meta_data ->> 'display_name', '')), 24), ''));
  return new;
end $$;

alter table public.friendships add column if not exists accepted_at timestamptz;
update public.friendships set accepted_at = created_at where status = 'accepted' and accepted_at is null;

create or replace function public.are_friends(a uuid, b uuid) returns boolean
language sql security definer set search_path = public stable as $$
  select exists (select 1 from public.friendships f where f.status = 'accepted'
    and ((f.requester = a and f.addressee = b) or (f.requester = b and f.addressee = a)));
$$;
grant execute on function public.are_friends(uuid, uuid) to authenticated;

create table if not exists public.messages (
  id bigint generated always as identity primary key,
  sender uuid not null references public.profiles (id) on delete cascade,
  recipient uuid not null references public.profiles (id) on delete cascade,
  body text not null check (char_length(body) between 1 and 1000),
  created_at timestamptz not null default now(),
  read_at timestamptz
);
create index if not exists messages_recipient on public.messages (recipient, created_at desc);
create index if not exists messages_sender on public.messages (sender, created_at desc);
alter table public.messages enable row level security;
drop policy if exists "read own messages" on public.messages;
create policy "read own messages" on public.messages for select to authenticated using (auth.uid() in (sender, recipient));
drop policy if exists "message friends" on public.messages;
create policy "message friends" on public.messages for insert to authenticated with check (sender = auth.uid() and public.are_friends(sender, recipient));
drop policy if exists "mark received as read" on public.messages;
create policy "mark received as read" on public.messages for update to authenticated using (recipient = auth.uid()) with check (recipient = auth.uid());
-- recipients may only change read_at
revoke update on public.messages from authenticated;
grant update (read_at) on public.messages to authenticated;
-- ---------------------------------------------------------------------------
-- v1.1.2 migration: nationality shown next to the profile photo
-- ISO 3166-1 alpha-2 code (TR, DE, NL …) or a UK home nation (GB-ENG, GB-SCT, GB-WLS, GB-NIR).
-- Users already update their own row through the "users update own profile" policy.
alter table public.profiles add column if not exists country text;
alter table public.profiles drop constraint if exists country_code;
alter table public.profiles add constraint country_code check (country is null or country ~ '^[A-Z]{2}(-[A-Z]{3})?$');

-- ---------------------------------------------------------------------------
-- v1.2.0 security migration (applied to the live project on 2026-12-13)
begin;

-- ---------- 1. friendships: who may change what ----------
-- Clients may only send {requester, addressee} and later flip status to 'accepted'.
revoke insert, update on public.friendships from authenticated, anon;
grant insert (requester, addressee) on public.friendships to authenticated;
grant update (status) on public.friendships to authenticated;

drop policy if exists "accept requests" on public.friendships;
create policy "accept requests" on public.friendships for update to authenticated
  using (addressee = auth.uid() and status = 'pending')
  with check (addressee = auth.uid() and status = 'accepted');

-- accepted_at / created_at are set by the server, never by the client
create or replace function public.friendship_stamp() returns trigger
language plpgsql security definer set search_path = public as $$
begin
  if tg_op = 'INSERT' then
    new.created_at := now(); new.accepted_at := null; new.status := 'pending';
  elsif new.status = 'accepted' and old.status <> 'accepted' then
    new.accepted_at := now();
  end if;
  return new;
end $$;
drop trigger if exists friendship_stamp on public.friendships;
create trigger friendship_stamp before insert or update on public.friendships
  for each row execute function public.friendship_stamp();

-- ---------- 2. are_friends: only answers about yourself ----------
create or replace function public.are_friends(a uuid, b uuid) returns boolean
language sql security definer set search_path = public stable as $$
  select auth.uid() in (a, b) and exists (select 1 from public.friendships f where f.status = 'accepted'
    and ((f.requester = a and f.addressee = b) or (f.requester = b and f.addressee = a)));
$$;
revoke execute on function public.are_friends(uuid, uuid) from public, anon;
grant execute on function public.are_friends(uuid, uuid) to authenticated;

-- ---------- 3. messages: sender, recipient and body only; server sets the times ----------
revoke insert on public.messages from authenticated, anon;
grant insert (sender, recipient, body) on public.messages to authenticated;

-- ---------- 4. rate limits (anti-spam) ----------
create or replace function public.rate_limit_messages() returns trigger
language plpgsql security definer set search_path = public as $$
begin
  new.created_at := now(); new.read_at := null;
  if (select count(*) from public.messages where sender = new.sender and created_at > now() - interval '1 minute') >= 20 then
    raise exception 'rate limit: too many messages' using errcode = 'P0001';
  end if;
  return new;
end $$;
drop trigger if exists rate_limit_messages on public.messages;
create trigger rate_limit_messages before insert on public.messages
  for each row execute function public.rate_limit_messages();

create or replace function public.rate_limit_friend_requests() returns trigger
language plpgsql security definer set search_path = public as $$
begin
  if (select count(*) from public.friendships where requester = new.requester and created_at > now() - interval '1 hour') >= 30 then
    raise exception 'rate limit: too many friend requests' using errcode = 'P0001';
  end if;
  return new;
end $$;
drop trigger if exists rate_limit_friend_requests on public.friendships;
create trigger rate_limit_friend_requests before insert on public.friendships
  for each row execute function public.rate_limit_friend_requests();

-- ---------- 5. matches: only you and your friends as participants, bounded size ----------
drop policy if exists "insert own matches" on public.matches;
create policy "insert own matches" on public.matches for insert to authenticated
with check (
  owner = auth.uid()
  and pg_column_size(data) < 524288
  and not exists (select 1 from unnest(participants) p where p <> auth.uid() and not public.are_friends(auth.uid(), p))
);
drop policy if exists "update own matches" on public.matches;
create policy "update own matches" on public.matches for update to authenticated
using (owner = auth.uid())
with check (
  owner = auth.uid()
  and pg_column_size(data) < 524288
  and not exists (select 1 from unnest(participants) p where p <> auth.uid() and not public.are_friends(auth.uid(), p))
);

-- ---------- 6. profiles: only these columns, photo only from your own storage folder ----------
revoke update on public.profiles from authenticated, anon;
grant update (username, display_name, avatar_url, country, stats, updated_at) on public.profiles to authenticated;

alter table public.profiles drop constraint if exists avatar_url_own;
alter table public.profiles add constraint avatar_url_own check (
  avatar_url is null
  or avatar_url like 'https://hfbhaonenadlkxrkttjm.supabase.co/storage/v1/object/public/avatars/' || id::text || '/%'
) not valid;

alter table public.profiles drop constraint if exists stats_shape;
alter table public.profiles add constraint stats_shape check (
  jsonb_typeof(stats) = 'object' and pg_column_size(stats) < 4096
) not valid;

-- ---------- 7. avatar bucket: small images only ----------
update storage.buckets
   set file_size_limit = 1048576, allowed_mime_types = array['image/jpeg', 'image/png', 'image/webp']
 where id = 'avatars';
-- the app lists your own folder to delete old photo files
drop policy if exists "avatar list own folder" on storage.objects;
create policy "avatar list own folder" on storage.objects for select to authenticated
  using (bucket_id = 'avatars' and (storage.foldername(name))[1] = auth.uid()::text);

-- ---------- 8. delete my account (KVKK / GDPR) ----------
-- The app removes the photo files through the Storage API first, then calls this.
-- profiles, friendships, messages and matches go with it (on delete cascade).
create or replace function public.delete_my_account() returns void
language plpgsql security definer set search_path = public as $$
begin
  if auth.uid() is null then raise exception 'not signed in'; end if;
  delete from auth.users where id = auth.uid();
end $$;
revoke execute on function public.delete_my_account() from public, anon;
grant execute on function public.delete_my_account() to authenticated;

commit;

-- ---------- After running: checks (read-only, run one at a time) ----------
-- a) Existing photos that point anywhere else (should return 0 rows; if not, set those avatar_url to null):
--    select id, username, avatar_url from public.profiles
--     where avatar_url is not null
--       and avatar_url not like 'https://hfbhaonenadlkxrkttjm.supabase.co/storage/v1/object/public/avatars/' || id::text || '/%';
-- b) Matches listing someone who is not the owner's friend (possible injected rows):
--    select m.id, m.owner, m.participants, m.played_at from public.matches m
--     where exists (select 1 from unnest(m.participants) p where p <> m.owner and not exists (
--       select 1 from public.friendships f where f.status = 'accepted'
--         and ((f.requester = m.owner and f.addressee = p) or (f.requester = p and f.addressee = m.owner))));
-- c) When (a) is clean, make the photo rule cover old rows too:
--    alter table public.profiles validate constraint avatar_url_own;
--    alter table public.profiles validate constraint stats_shape;

-- ====================================================================================================
-- v1.2.1: camera scoring — dart samples of signed-in players (since v1.2.5a always sent; players can delete them)
-- Pictures are private: only the owner (and the project owner in the dashboard) can read them.
-- ====================================================================================================
begin;

create table if not exists public.cam_samples (
  id uuid primary key,
  owner uuid not null default auth.uid() references auth.users(id) on delete cascade,
  created_at timestamptz not null default now(),
  corrected boolean not null,
  n smallint not null check (n between 0 and 25),
  m smallint not null check (m between 1 and 3),
  tip_x real check (tip_x between -300 and 300),
  tip_y real check (tip_y between -300 and 300),
  h real check (h between -40 and 40),
  guess jsonb check (guess is null or (jsonb_typeof(guess) = 'object' and octet_length(guess::text) < 600)),
  pose jsonb check (pose is null or (jsonb_typeof(pose) = 'object' and octet_length(pose::text) < 300)),
  image text check (image is null or image = owner::text || '/' || id::text || '.jpg'),
  app text check (char_length(app) < 20)
);
create index if not exists cam_samples_owner on public.cam_samples (owner);
alter table public.cam_samples enable row level security;
revoke all on public.cam_samples from anon, authenticated;
grant select, insert, delete on public.cam_samples to authenticated;

-- limits per player: 5000 darts, 300 pictures (security definer: a policy may not query its own table)
create or replace function public.cam_rows_ok() returns boolean language sql stable security definer set search_path = '' as $$
  select count(*) < 5000 from public.cam_samples where owner = auth.uid() $$;
create or replace function public.cam_files_ok() returns boolean language sql stable security definer set search_path = '' as $$
  select count(*) < 300 from storage.objects where bucket_id = 'cam-samples' and (storage.foldername(name))[1] = auth.uid()::text $$;
revoke execute on function public.cam_rows_ok(), public.cam_files_ok() from public, anon;
grant execute on function public.cam_rows_ok(), public.cam_files_ok() to authenticated;

drop policy if exists "cam samples insert own" on public.cam_samples;
create policy "cam samples insert own" on public.cam_samples for insert to authenticated with check (owner = auth.uid() and public.cam_rows_ok());
drop policy if exists "cam samples read own" on public.cam_samples;
create policy "cam samples read own" on public.cam_samples for select to authenticated using (owner = auth.uid());
drop policy if exists "cam samples delete own" on public.cam_samples;
create policy "cam samples delete own" on public.cam_samples for delete to authenticated using (owner = auth.uid());

insert into storage.buckets (id, name, public, file_size_limit, allowed_mime_types)
values ('cam-samples', 'cam-samples', false, 262144, array['image/jpeg'])
on conflict (id) do update set public = false, file_size_limit = 262144, allowed_mime_types = array['image/jpeg'];
drop policy if exists "cam pictures upload own folder" on storage.objects;
create policy "cam pictures upload own folder" on storage.objects for insert to authenticated
  with check (bucket_id = 'cam-samples' and (storage.foldername(name))[1] = auth.uid()::text and public.cam_files_ok());
drop policy if exists "cam pictures list own folder" on storage.objects;
create policy "cam pictures list own folder" on storage.objects for select to authenticated
  using (bucket_id = 'cam-samples' and (storage.foldername(name))[1] = auth.uid()::text);
drop policy if exists "cam pictures delete own folder" on storage.objects;
create policy "cam pictures delete own folder" on storage.objects for delete to authenticated
  using (bucket_id = 'cam-samples' and (storage.foldername(name))[1] = auth.uid()::text);

-- What everybody's darts taught us, as one number: the median over players of each player's average.
-- Given out only when at least 3 players with 20+ darts took part, so nobody can be singled out or steer it alone.
create or replace function public.cam_tuning() returns json language sql stable security definer set search_path = '' as $$
  with p as (select owner, avg(h) as h, count(*) as c from public.cam_samples where h is not null group by owner having count(*) >= 20)
  select case when count(*) >= 3
    then json_build_object('h0', round((percentile_cont(0.5) within group (order by h))::numeric, 2), 'darts', sum(c))
    else json_build_object('h0', 0, 'darts', 0) end from p $$;
revoke execute on function public.cam_tuning() from public;
grant execute on function public.cam_tuning() to anon, authenticated;

commit;

-- ====================================================================================================
-- v1.2.3: another device as the camera — my own second device, or a friend's phone after they accept.
-- The table only pairs two devices. Darts and board pictures go over a private realtime channel "cam:<id>"
-- that only the two paired accounts can join; nothing of that is stored.
-- ====================================================================================================
begin;

create table if not exists public.cam_links (
  id uuid primary key default gen_random_uuid(),
  screen uuid not null references public.profiles (id) on delete cascade,
  camera uuid not null references public.profiles (id) on delete cascade,
  screen_dev text not null check (char_length(screen_dev) between 8 and 40),
  screen_name text not null default '' check (char_length(screen_name) <= 40),
  cam_dev text check (char_length(cam_dev) between 8 and 40),
  cam_name text check (char_length(cam_name) <= 40),
  status text not null default 'pending' check (status in ('pending', 'accepted', 'declined', 'ended')),
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now()
);
create index if not exists cam_links_screen on public.cam_links (screen, created_at desc);
create index if not exists cam_links_camera on public.cam_links (camera, created_at desc);
alter table public.cam_links enable row level security;
-- read only for clients; every change goes through the functions below
revoke all on public.cam_links from anon, authenticated;
grant select on public.cam_links to authenticated;
drop policy if exists "cam links read own" on public.cam_links;
create policy "cam links read own" on public.cam_links for select to authenticated using (auth.uid() in (screen, camera));

-- Ask for a camera: my own other device (who = me) or a friend.
create or replace function public.cam_ask(who uuid, dev text, dev_name text) returns uuid
language plpgsql security definer set search_path = '' as $$
declare me uuid := auth.uid(); new_id uuid;
begin
  if me is null then raise exception 'not signed in'; end if;
  if who is null or (who <> me and not public.are_friends(me, who)) then raise exception 'not friends' using errcode = '42501'; end if;
  perform pg_advisory_xact_lock(hashtextextended(me::text, 7));
  if (select count(*) from public.cam_links where screen = me and created_at > now() - interval '10 minutes') >= 20 then
    raise exception 'rate limit: too many camera requests' using errcode = 'P0001';
  end if;
  delete from public.cam_links where screen = me and created_at < now() - interval '1 day';
  update public.cam_links set status = 'ended', updated_at = now() where screen = me and screen_dev = dev and status in ('pending', 'accepted');
  insert into public.cam_links (screen, camera, screen_dev, screen_name) values (me, who, dev, left(coalesce(dev_name, ''), 40)) returning id into new_id;
  return new_id;
end $$;

-- Answer a request. The first device that accepts gets it; a request is valid for 3 minutes.
create or replace function public.cam_answer(link uuid, ok boolean, dev text, dev_name text) returns boolean
language plpgsql security definer set search_path = '' as $$
begin
  update public.cam_links set status = case when ok then 'accepted' else 'declined' end, cam_dev = dev, cam_name = left(coalesce(dev_name, ''), 40), updated_at = now()
   where id = link and camera = auth.uid() and status = 'pending' and created_at > now() - interval '3 minutes'
     and not (screen = camera and screen_dev = dev);
  return found;
end $$;

-- Either side can end it at any time.
create or replace function public.cam_end(link uuid) returns void
language sql security definer set search_path = '' as $$
  update public.cam_links set status = 'ended', updated_at = now()
   where id = link and auth.uid() in (screen, camera) and status in ('pending', 'accepted') $$;

-- Requests waiting for me (server clock, so a wrong phone clock does not matter).
create or replace function public.cam_pending() returns setof public.cam_links
language sql stable security invoker set search_path = '' as $$
  select * from public.cam_links where camera = auth.uid() and status = 'pending' and created_at > now() - interval '3 minutes' order by created_at desc limit 5 $$;

-- May I use this realtime channel? Only the two paired accounts, only while accepted, 12 hours at most.
create or replace function public.cam_topic_ok(topic text) returns boolean
language sql stable security definer set search_path = '' as $$
  select exists (select 1 from public.cam_links l where 'cam:' || l.id::text = topic and auth.uid() in (l.screen, l.camera)
    and l.status = 'accepted' and l.updated_at > now() - interval '12 hours') $$;

revoke execute on function public.cam_ask(uuid, text, text), public.cam_answer(uuid, boolean, text, text), public.cam_end(uuid), public.cam_pending(), public.cam_topic_ok(text) from public, anon;
grant execute on function public.cam_ask(uuid, text, text), public.cam_answer(uuid, boolean, text, text), public.cam_end(uuid), public.cam_pending(), public.cam_topic_ok(text) to authenticated;

drop policy if exists "cam link receive" on realtime.messages;
create policy "cam link receive" on realtime.messages for select to authenticated using (extension = 'broadcast' and public.cam_topic_ok((select realtime.topic())));
drop policy if exists "cam link send" on realtime.messages;
create policy "cam link send" on realtime.messages for insert to authenticated with check (extension = 'broadcast' and public.cam_topic_ok((select realtime.topic())));

-- requests and answers show up at once (row level security applies here too)
do $$ begin
  if not exists (select 1 from pg_publication_tables where pubname = 'supabase_realtime' and schemaname = 'public' and tablename = 'cam_links') then
    alter publication supabase_realtime add table public.cam_links;
  end if;
end $$;

commit;

-- ====================================================================================================
-- v1.2.7: online play — two players anywhere in the world.
-- online_matches pairs two accounts, online_log keeps the visits in the order they arrived (append only, one row per visit).
-- Clients never write to the tables: every change goes through the functions below. Video goes from device to device
-- (or as small pictures over the private channel "game:<id>") and is never stored.
-- ====================================================================================================
begin;

create table if not exists public.online_matches (
  id uuid primary key default gen_random_uuid(),
  host uuid not null references public.profiles (id) on delete cascade,
  guest uuid references public.profiles (id) on delete cascade,
  target uuid references public.profiles (id) on delete cascade, -- an invitation for this player only
  game jsonb not null check (jsonb_typeof(game) = 'object' and octet_length(game::text) < 400),
  cam boolean not null default false, -- both players must show their board
  status text not null default 'open' check (status in ('open', 'playing', 'done', 'ended', 'declined')),
  first smallint not null default 0 check (first in (0, 1)),
  ended_by uuid,
  host_seen timestamptz not null default now(),
  guest_seen timestamptz,
  created_at timestamptz not null default now(),
  started_at timestamptz
);
create index if not exists online_matches_open on public.online_matches (created_at desc) where status = 'open';
create index if not exists online_matches_host on public.online_matches (host, created_at desc);
create index if not exists online_matches_guest on public.online_matches (guest, created_at desc);
create index if not exists online_matches_target on public.online_matches (target, created_at desc);
create index if not exists online_matches_age on public.online_matches (created_at);

create table if not exists public.online_log (
  match_id uuid not null references public.online_matches (id) on delete cascade,
  n integer not null check (n between 0 and 1999),
  who uuid not null references public.profiles (id) on delete cascade,
  act jsonb not null check (jsonb_typeof(act) = 'object' and octet_length(act::text) < 300),
  primary key (match_id, n)
);

create table if not exists public.online_blocks (
  owner uuid not null default auth.uid() references public.profiles (id) on delete cascade,
  blocked uuid not null references public.profiles (id) on delete cascade,
  created_at timestamptz not null default now(),
  primary key (owner, blocked)
);
create index if not exists online_blocks_blocked on public.online_blocks (blocked);

alter table public.online_matches enable row level security;
alter table public.online_log enable row level security;
alter table public.online_blocks enable row level security;
revoke all on public.online_matches, public.online_log, public.online_blocks from anon, authenticated;
grant select on public.online_matches, public.online_log, public.online_blocks to authenticated;

create or replace function public.online_member(m uuid) returns boolean
language sql stable security definer set search_path = '' as $$
  select exists (select 1 from public.online_matches o where o.id = m and auth.uid() in (o.host, o.guest)) $$;

drop policy if exists "online matches read own" on public.online_matches;
create policy "online matches read own" on public.online_matches for select to authenticated using (auth.uid() in (host, guest, target));
drop policy if exists "online log read own" on public.online_log;
create policy "online log read own" on public.online_log for select to authenticated using (public.online_member(match_id));
drop policy if exists "online blocks read own" on public.online_blocks;
create policy "online blocks read own" on public.online_blocks for select to authenticated using (owner = auth.uid());

-- internal: did one of the two block the other?
create or replace function public.online_blocked(a uuid, b uuid) returns boolean
language sql stable security definer set search_path = '' as $$
  select exists (select 1 from public.online_blocks where (owner = a and blocked = b) or (owner = b and blocked = a)) $$;

-- Open a match for everybody (who = null), or invite a friend / the opponent of the last hours.
create or replace function public.online_create(game jsonb, cam boolean, who uuid default null) returns uuid
language plpgsql security definer set search_path = '' as $$
declare me uuid := auth.uid(); new_id uuid;
begin
  if me is null then raise exception 'not signed in'; end if;
  if who = me then raise exception 'not allowed' using errcode = '42501'; end if;
  if who is not null and (public.online_blocked(me, who) or not (public.are_friends(me, who) or exists (
      select 1 from public.online_matches m where m.started_at > now() - interval '3 hours' and ((m.host = me and m.guest = who) or (m.host = who and m.guest = me))))) then
    raise exception 'not friends' using errcode = '42501';
  end if;
  perform pg_advisory_xact_lock(hashtextextended(me::text, 8));
  if (select count(*) from public.online_matches m where m.host = me and m.created_at > now() - interval '10 minutes') >= 30 then
    raise exception 'rate limit: too many matches' using errcode = 'P0001';
  end if;
  delete from public.online_matches m where m.created_at < now() - interval '3 days';
  update public.online_matches m set status = 'ended', ended_by = me where m.host = me and m.status = 'open';
  insert into public.online_matches (host, target, game, cam) values (me, who, online_create.game, coalesce(online_create.cam, false)) returning id into new_id;
  return new_id;
end $$;

-- Matches waiting for an opponent. The host's app reports every few seconds; without it the match disappears.
create or replace function public.online_lobby() returns table (id uuid, game jsonb, cam boolean, created_at timestamptz, host uuid, name text, photo text, country text, stats jsonb)
language sql stable security definer set search_path = '' as $$
  select m.id, m.game, m.cam, m.created_at, p.id, coalesce(p.display_name, p.username), p.avatar_url, p.country, jsonb_build_object('avg', p.stats -> 'avg', 'mpr', p.stats -> 'mpr')
    from public.online_matches m join public.profiles p on p.id = m.host
   where auth.uid() is not null and m.status = 'open' and m.target is null and m.host <> auth.uid() and m.host_seen > now() - interval '45 seconds'
     and not public.online_blocked(m.host, auth.uid())
   order by m.created_at desc limit 50 $$;

-- The first player who joins gets it. Who throws first is drawn by the server.
create or replace function public.online_join(match uuid) returns boolean
language plpgsql security definer set search_path = '' as $$
declare me uuid := auth.uid(); ok boolean;
begin
  if me is null then raise exception 'not signed in'; end if;
  update public.online_matches m set guest = me, status = 'playing', first = (random() < 0.5)::int, guest_seen = now(), started_at = now()
   where m.id = match and m.status = 'open' and m.host <> me and (m.target is null or m.target = me)
     and m.host_seen > now() - interval '60 seconds' and not public.online_blocked(m.host, me);
  ok := found;
  if ok then update public.online_matches m set status = 'ended', ended_by = me where m.host = me and m.status = 'open'; end if;
  return ok;
end $$;

-- Append one visit. `at` is the place I expect it to get; the answer is the new length, or the current length when somebody else was faster.
create or replace function public.online_push(match uuid, at integer, act jsonb) returns integer
language plpgsql security definer set search_path = '' as $$
declare me uuid := auth.uid(); m public.online_matches; len integer; old public.online_log;
begin
  select * into m from public.online_matches o where o.id = match and me in (o.host, o.guest) for update;
  if not found then raise exception 'not allowed' using errcode = '42501'; end if;
  select count(*) into len from public.online_log l where l.match_id = match;
  if at = len - 1 then -- my own message again, because the answer got lost?
    select * into old from public.online_log l where l.match_id = match and l.n = at;
    if old.who = me and old.act = online_push.act then return len; end if;
  end if;
  if m.status <> 'playing' or at <> len then return -1 - len; end if;
  insert into public.online_log (match_id, n, who, act) values (match, at, me, online_push.act);
  if me = m.host then update public.online_matches o set host_seen = now() where o.id = match; else update public.online_matches o set guest_seen = now() where o.id = match; end if;
  return len + 1;
end $$;

-- "I am still here"; answers with what is new. away: seconds since the other player reported.
create or replace function public.online_ping(match uuid) returns json
language plpgsql security definer set search_path = '' as $$
declare me uuid := auth.uid(); m public.online_matches;
begin
  update public.online_matches o set host_seen = case when o.host = me then now() else o.host_seen end, guest_seen = case when o.guest = me then now() else o.guest_seen end
   where o.id = match and me in (o.host, o.guest) returning * into m;
  if not found then return null; end if;
  return json_build_object('status', m.status, 'ended_by', m.ended_by, 'n', (select count(*) from public.online_log l where l.match_id = match),
    'away', extract(epoch from now() - (case when m.host = me then m.guest_seen else m.host_seen end))::int);
end $$;

-- Cancel an open match, turn down an invitation, or give up a running match.
create or replace function public.online_leave(match uuid) returns void
language sql security definer set search_path = '' as $$
  update public.online_matches m set ended_by = auth.uid(), status = case when m.status = 'open' and m.target = auth.uid() then 'declined' else 'ended' end
   where m.id = match and m.status in ('open', 'playing') and (auth.uid() in (m.host, m.guest) or (m.status = 'open' and m.target = auth.uid())) $$;

-- The other player has been gone for two minutes: the match is over.
create or replace function public.online_claim(match uuid) returns boolean
language plpgsql security definer set search_path = '' as $$
declare me uuid := auth.uid();
begin
  update public.online_matches m set status = 'ended', ended_by = case when m.host = me then m.guest else m.host end
   where m.id = match and m.status = 'playing' and me in (m.host, m.guest) and (case when m.host = me then m.guest_seen else m.host_seen end) < now() - interval '2 minutes';
  return found;
end $$;

create or replace function public.online_done(match uuid) returns void
language sql security definer set search_path = '' as $$
  update public.online_matches m set status = 'done' where m.id = match and m.status = 'playing' and auth.uid() in (m.host, m.guest) $$;

-- Blocked players do not see each other's matches and cannot play each other.
create or replace function public.online_block(who uuid, block boolean) returns void
language plpgsql security definer set search_path = '' as $$
declare me uuid := auth.uid();
begin
  if me is null or who is null or who = me then raise exception 'not allowed' using errcode = '42501'; end if;
  if not block then delete from public.online_blocks where owner = me and blocked = who; return; end if;
  if (select count(*) from public.online_blocks where owner = me) >= 500 then raise exception 'rate limit: too many blocks' using errcode = 'P0001'; end if;
  insert into public.online_blocks (owner, blocked) values (me, who) on conflict do nothing;
end $$;

create or replace function public.online_topic_ok(topic text) returns boolean
language sql stable security definer set search_path = '' as $$
  select exists (select 1 from public.online_matches m where 'game:' || m.id::text = topic and auth.uid() in (m.host, m.guest)
    and m.status = 'playing' and m.started_at > now() - interval '12 hours') $$;

revoke execute on function public.online_member(uuid), public.online_blocked(uuid, uuid), public.online_create(jsonb, boolean, uuid), public.online_lobby(), public.online_join(uuid),
  public.online_push(uuid, integer, jsonb), public.online_ping(uuid), public.online_leave(uuid), public.online_claim(uuid), public.online_done(uuid), public.online_block(uuid, boolean), public.online_topic_ok(text) from public, anon;
revoke execute on function public.online_blocked(uuid, uuid) from authenticated;
grant execute on function public.online_member(uuid), public.online_create(jsonb, boolean, uuid), public.online_lobby(), public.online_join(uuid),
  public.online_push(uuid, integer, jsonb), public.online_ping(uuid), public.online_leave(uuid), public.online_claim(uuid), public.online_done(uuid), public.online_block(uuid, boolean), public.online_topic_ok(text) to authenticated;

drop policy if exists "online game receive" on realtime.messages;
create policy "online game receive" on realtime.messages for select to authenticated using (extension = 'broadcast' and public.online_topic_ok((select realtime.topic())));
drop policy if exists "online game send" on realtime.messages;
create policy "online game send" on realtime.messages for insert to authenticated with check (extension = 'broadcast' and public.online_topic_ok((select realtime.topic())));

-- invitations and joins show up at once
do $$ begin
  if not exists (select 1 from pg_publication_tables where pubname = 'supabase_realtime' and schemaname = 'public' and tablename = 'online_matches') then
    alter publication supabase_realtime add table public.online_matches;
  end if;
end $$;

commit;
