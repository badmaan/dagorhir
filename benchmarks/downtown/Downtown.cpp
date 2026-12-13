// Offline story-mode stress scene. Loaded only by the isolated benchmark copy.
#include <windows.h>
#include <cstdio>
#include <cstdint>
#include <cmath>
#include <share.h>
#include <string>
#include "natives.h"

namespace {
const Vector3 center{-798.f,-191.f,1.9f};
constexpr uint32_t item=0xF2FB85F4;
constexpr float tau=6.283185307f;
struct Frame { double t; float pitch,yaw; };
constexpr Frame view[]={
    {0.000,-0.150000f,1.4900000f},
    {0.403,-0.150000f,1.4300000f},
    {0.804,-0.130000f,0.8800000f},
    {1.219,-0.100000f,0.2200000f},
    {1.633,-0.100000f,-0.4600000f},
    {2.058,-0.120000f,-1.1400000f},
    {2.485,-0.130000f,-1.8200000f},
    {2.890,-0.090000f,-2.4900000f},
    {3.295,-0.100000f,-3.1300000f},
    {3.712,-0.080000f,-3.8031853f},
    {4.133,-0.070000f,-4.5031853f},
    {4.534,-0.100000f,-5.1431853f},
    {4.968,-0.100000f,-5.8331853f},
    {5.386,-0.100000f,-6.5231853f},
    {5.787,-0.070000f,-7.1731853f},
    {6.215,-0.090000f,-7.8731853f},
    {6.630,-0.080000f,-8.5431853f},
    {7.033,-0.050000f,-9.1931853f},
    {7.437,-0.050000f,-9.6963706f},
    {7.838,-0.080000f,-10.1763706f},
    {8.247,-0.050000f,-10.6663706f},
    {8.677,-0.060000f,-11.1863706f},
    {9.087,-0.060000f,-11.6663706f},
    {9.520,-0.040000f,-12.1963706f},
    {9.925,-0.060000f,-12.5863706f},
    {10.337,-0.060000f,-12.8863706f},
    {10.750,-0.050000f,-13.3963706f},
    {11.158,-0.040000f,-13.8763706f},
    {11.561,0.020000f,-14.2763706f},
    {11.991,0.010000f,-14.7563706f},
    {12.404,-0.030000f,-15.2363706f},
    {12.810,-0.020000f,-15.6963706f},
    {13.223,-0.020000f,-16.1795559f},
    {13.642,0.020000f,-16.6695559f},
    {14.066,-0.000000f,-17.1895559f},
    {14.474,-0.000000f,-17.6795559f},
    {14.904,-0.010000f,-18.1995559f},
    {15.324,-0.010000f,-18.1595559f},
    {15.737,0.010000f,-17.5195559f},
    {16.163,0.050000f,-16.8295559f},
    {16.578,-0.020000f,-16.1595559f},
    {17.000,-0.020000f,-15.4763706f},
    {17.408,-0.020000f,-14.8163706f},
    {17.833,0.010000f,-14.1463706f},
    {18.258,0.000000f,-13.4363706f},
    {18.673,0.000000f,-12.7763706f},
    {19.073,0.050000f,-12.1563706f},
    {19.477,0.010000f,-11.4663706f},
    {19.911,0.010000f,-10.7863706f},
    {20.323,0.050000f,-10.1163706f},
    {20.728,0.010000f,-9.4563706f},
    {21.153,0.000000f,-8.7631853f},
    {21.565,0.040000f,-8.1031853f},
    {21.997,0.050000f,-7.3931853f},
    {22.409,0.030000f,-6.7231853f},
    {22.828,0.030000f,-6.0631853f},
    {23.245,0.040000f,-5.3731853f},
    {23.674,0.070000f,-4.6931853f},
    {24.098,0.070000f,-4.1331853f},
    {24.521,0.040000f,-4.6331853f},
    {24.935,0.070000f,-5.2931853f},
    {25.357,0.060000f,-5.9731853f},
    {25.781,0.100000f,-6.6631853f},
    {26.186,0.090000f,-7.3431853f},
    {26.606,0.070000f,-8.0031853f},
    {27.018,0.100000f,-8.6731853f},
    {27.451,0.090000f,-9.3831853f},
    {27.858,0.090000f,-10.0363706f},
    {28.275,0.090000f,-10.7063706f},
    {28.678,0.140000f,-11.3463706f},
    {29.100,0.100000f,-12.0363706f},
    {29.514,0.090000f,-12.7063706f},
    {29.920,0.100000f,-13.3563706f},
    {30.349,0.080000f,-14.0463706f},
    {30.757,0.100000f,-14.7063706f},
    {31.180,0.120000f,-15.3663706f},
    {31.594,0.110000f,-16.0495559f},
    {32.029,0.160000f,-16.7395559f},
    {32.439,0.100000f,-17.3695559f},
    {32.867,0.110000f,-18.0895559f},
    {33.279,0.080000f,-18.7395559f},
    {33.694,0.090000f,-19.4395559f},
    {34.106,0.090000f,-20.0995559f},
    {34.544,0.090000f,-20.7895559f},
    {34.960,0.100000f,-21.4695559f},
    {35.397,0.110000f,-22.1727412f},
    {35.815,0.110000f,-22.8527412f},
};
constexpr float launchYaw[]={1.370f,-0.210f,-1.870f,2.720f,1.080f,-0.590f,-2.210f,2.650f,1.380f,0.180f,-0.790f,-1.910f,-3.100f,1.980f,0.760f,1.490f,-3.120f,-1.460f,0.180f,1.840f,-2.770f,-1.110f,0.550f,2.160f,0.760f,-0.910f,-2.550f,2.080f,0.410f,-1.210f,-2.870f,1.790f};

Vector3 direction(double t){
    size_t i=1;
    while(i+1<sizeof(view)/sizeof(view[0]) && t>view[i].t) ++i;
    auto a=view[i-1],b=view[i];
    float f=float((t-a.t)/(b.t-a.t));
    return {a.pitch+(b.pitch-a.pitch)*f,0,remainderf(a.yaw+(b.yaw-a.yaw)*f,tau)};
}
constexpr Vector3 anchor{-797.79f,-190.89f,3.11f};
void follow(Vector3 eye, double t){
    auto r=direction(t<0?0:t);
    auto next=direction(t<0?0:t+.10);
    float x=-remainderf(next.z-r.z,tau)/.162f + 4.2f*remainderf(eye.z-r.z,tau);
    float y=(eye.x-next.x)*3.2f;
    if(t<0) {
        x=4.f*remainderf(eye.z-r.z-.06f,tau);
        y=2.f*(eye.x-r.x);
    }
    auto clamp=[](float x) { return fmaxf(-1.f,fminf(1.f,x)); };
    PAD::SET_CONTROL_VALUE_NEXT_FRAME(0,0xA987235Fu,clamp(x));
    PAD::SET_CONTROL_VALUE_NEXT_FRAME(0,0xD2047988u,clamp(y));
}

struct Model { const char* name; uint64_t key; };
constexpr Model fleet[]={{"sultan",0x17E47FD641C94862ull},{"banshee",0x4892BE1F9E76DE37ull},
    {"buffalo",0x4A107770FE63D53Aull},{"rebel",0xE6D023B848F1A02Cull},
    {"duster",0xA44599A225B944EEull},{"mammatus",0x67A1CBFE0ADDFD54ull},{"dodo",0xAFBE251620DAF34Dull}};
struct Drop {
    Entity v{};
    int model=0;
    double launch=-1,impact=-1;
    bool blast=false;
    bool shown=false;
};
Drop pool[32];
FILE *logfile;
std::string root;
double freq;
long long clockNow(){ LARGE_INTEGER t; QueryPerformanceCounter(&t);return t.QuadPart; }
void emit(const char* msg,const char* fmt="",...){
    char detail[320]{};
    va_list v; va_start(v,fmt);vsnprintf(detail,sizeof(detail),fmt,v);va_end(v);
    fprintf(logfile,"%lld,%s,%s\n",clockNow(),msg,detail);fflush(logfile);
}
bool flag(const char* name){return GetFileAttributesA((root+name).c_str())!=INVALID_FILE_ATTRIBUTES;}
bool waitFlag(const char* name){
    auto begin=clockNow();
    while(!flag(name)){if((clockNow()-begin)/freq>360)return false; WAIT(150);}
    return true;
}
bool alive(Entity e){return e.valid() && ENTITY::DOES_ENTITY_EXIST(e);}

// Windows process age, matching gameinput/script.rs. The first line of
// LARP_INPUT_SCRIPT carries the start age for both sides of the test.
double targetAge() {
    char path[1024]{};
    DWORD n=GetEnvironmentVariableA("LARP_INPUT_SCRIPT",path,sizeof path);
    if (!n || n>=sizeof path) return 0;
    FILE* f=_fsopen(path,"r",_SH_DENYNO);
    if (!f) return 0;
    double seconds=0;
    int ok=fscanf(f,"# start %lf",&seconds);
    fclose(f);
    return ok==1 ? seconds : 0;
}
double processAge() {
    FILETIME created,exited,kernel,user,now;
    if(!GetProcessTimes(GetCurrentProcess(),&created,&exited,&kernel,&user)) return -1;
    GetSystemTimePreciseAsFileTime(&now);
    auto timestamp=[](FILETIME ft){
        return (static_cast<long long>(ft.dwHighDateTime)<<32) | ft.dwLowDateTime;
    };
    return (timestamp(now)-timestamp(created))/1e7;
}
void protect(Ped p){
    ENTITY::SET_ENTITY_INVINCIBLE(p,TRUE);
    ENTITY::SET_ENTITY_CAN_BE_DAMAGED(p,FALSE);
    PED::SET_PED_CAN_RAGDOLL(p,FALSE);
    WEAPON::SET_PED_INFINITE_AMMO_CLIP(p,TRUE);
}
void selectItem(Ped p){
    WEAPON::SET_CURRENT_PED_WEAPON(p,item,TRUE,0,FALSE,FALSE,0);
}
void run(){
    LARGE_INTEGER hz;QueryPerformanceFrequency(&hz);freq=double(hz.QuadPart);
    emit("boot","hz=%lld build=%u hook=%u",hz.QuadPart,getGameVersion(),getHookVersion());
    if(getGameVersion()!=1794606036 || !waitFlag("setup")) return;
    Ped p=PLAYER::PLAYER_PED_ID();
    if(!alive(p)){emit("fail","missing player");return;}
    int owner=SCRIPT::GET_ID_OF_THIS_THREAD();
    auto home=ENTITY::GET_ENTITY_COORDS(p,FALSE);
    emit("entry","script=%d x=%.2f y=%.2f z=%.2f",owner,home.x,home.y,home.z);
    protect(p);
    STREAMING::REQUEST_COLLISION_AT_COORD(center);
    ENTITY::FREEZE_ENTITY_POSITION(p,TRUE);
    ENTITY::SET_ENTITY_COORDS(p,{center.x,center.y,center.z+1.4f},FALSE,FALSE,FALSE,FALSE,-1.f);
    for(int i=0;i<360;i++){
        WAIT(0);
        if(i>100&&ENTITY::HAS_COLLISION_LOADED_AROUND_ENTITY(p))break;
        if(i%30==0) STREAMING::REQUEST_COLLISION_AT_COORD(center);
    }
    ENTITY::FREEZE_ENTITY_POSITION(p,FALSE);
    WAIT(1400);
    Vector3 loc=ENTITY::GET_ENTITY_COORDS(p,FALSE);
    emit("downtown","x=%.2f y=%.2f z=%.2f collision=%d",loc.x,loc.y,loc.z,ENTITY::HAS_COLLISION_LOADED_AROUND_ENTITY(p));
    if(fabsf(loc.x-center.x)>10||fabsf(loc.y-center.y)>10||fabsf(loc.z-center.z)>8){emit("fail","position");return;}
    bool got=WEAPON::HAS_PED_GOT_WEAPON(p,item,0,FALSE);
    if(!got) got=giveWeapon(p,item);
    WAIT(200);
    emit("loadout","granted=%d owned=%d",got,WEAPON::HAS_PED_GOT_WEAPON(p,item,0,FALSE));
    selectItem(p);
    protect(p);
    int count=0;
    for(int i=0;i<32;i++){
        if(owner!=SCRIPT::GET_ID_OF_THIS_THREAD()){emit("fail","script changed");return;}
        int model=i%4==2?4+(i/4)%3:(i+i/4)%4;
        float a=tau*(i%8)/8.f;
        Vector3 origin{center.x+30*sinf(a),center.y+30*cosf(a),center.z+50.f+17.f*(i/8)};
        Entity e{};
        if(!spawnVehicle(fleet[model].key,origin,0,&e) || !alive(e)){
            emit("spawn_error","%d %s",i,fleet[model].name);break;
        }
        ENTITY::FREEZE_ENTITY_POSITION(e,TRUE);
        ENTITY::SET_ENTITY_INVINCIBLE(e,TRUE);
        pool[count].v=e;pool[count].model=model;
        auto key=vh::invoke<uint64_t>(0x6DEF2C9A2589560Cull,e);
        emit("spawn","%d %s verified=%d",count,fleet[model].name,key==fleet[model].key);count++;
        WAIT(0);
    }
    if(count!=32){emit("fail","too few vehicles");return;}
    protect(p);selectItem(p);WAIT(850);
    for(int i=0;i<count;i++){
        if(!alive(pool[i].v) || vh::invoke<uint64_t>(0x6DEF2C9A2589560Cull,pool[i].v)!=fleet[pool[i].model].key){emit("fail","fleet mismatch %d",i);return;}
    }
    ENTITY::FREEZE_ENTITY_POSITION(p,TRUE);
    const double age=processAge(), target=targetAge();
    if(age<0 || target-age<6.5){
        emit("fail","schedule missed age=%.4f target=%.4f",age,target); return;
    }
    const auto deadline=clockNow()+static_cast<long long>((target-age)*freq);
    emit("armed","age=%.4f target=%.4f qpc=%lld",age,target,deadline);
    // The existing controller starts a 45 s PresentMon recording at ready
    // and sends go after 4 s. Leave room before and after the 36 s route.
    while((deadline-clockNow())/freq>7.0) WAIT(75);
    emit("ready","vehicles=%d",count);
    while(!flag("go")){
        if(clockNow()>=deadline){emit("fail","go late");return;}
        WAIT(50);
    }
    while(clockNow()<deadline) {
        follow(CAM::GET_GAMEPLAY_CAM_ROT(2),-1);
        WAIT(0);
    }
    const auto start=clockNow();
    if ((start-deadline)/freq>.100){emit("fail","late by %.4f",(start-deadline)/freq);return;}
    emit("sync","age=%.6f target=%.6f delta_ms=%.3f",processAge(),target,(start-deadline)*1000./freq);
    emit("start","vehicles=%d",count);
    int next=0,tick=0,shots=0,hits=0,exploded=0,seen=0;
    double last=-1.0;
    for(;;){
        double t=(clockNow()-start)/freq;
        if(t>=36.0)break;
        if(!alive(p)||owner!=SCRIPT::GET_ID_OF_THIS_THREAD()){emit("fail","lost script or player");return;}
        protect(p);
        ENTITY::FREEZE_ENTITY_POSITION(p,TRUE);
        auto eye=CAM::GET_GAMEPLAY_CAM_ROT(2);
        follow(eye,t);
        loc=ENTITY::GET_ENTITY_COORDS(p,FALSE);
        ++tick;
        if(t-last>=.1){
            auto pos=CAM::GET_FINAL_RENDERED_CAM_COORD();
            auto final=CAM::GET_FINAL_RENDERED_CAM_ROT(2);
            emit("view","t=%.4f x=%.3f y=%.3f z=%.3f fov=%.3f active=%d pitch=%.4f yaw=%.4f",t,pos.x,pos.y,pos.z,CAM::GET_FINAL_RENDERED_CAM_FOV(),CAM::IS_GAMEPLAY_CAM_RENDERING(),final.x,final.z);
            emit("camera","t=%.3f pitch=%.4f yaw=%.4f x=%.2f y=%.2f z=%.2f",t,eye.x,eye.z,loc.x,loc.y,loc.z); last=t;
        }
        if(PED::IS_PED_SHOOTING(p)){shots++;emit("shot","frame=%d",tick);}
        if(next<count && t>=.45+next*1.025){
            int i=next++;Drop& d=pool[i];Entity e=d.v;
            if(!alive(e)){emit("missing","%d",i);continue;}
            bool plane=d.model>=4;
            float yaw=launchYaw[i];
            float dir=(i>=14&&i<23)?-1.f:1.f;
            float a=yaw-dir*(plane?.94f:.63f);
            float fx=-sinf(a),fy=cosf(a),sx=fy,sy=-fx;
            float side=(i%2?1.f:-1.f)*(plane?6.f:5.f);
            Vector3 pos{anchor.x+fx*(plane?27.f:19.f)+side*sx,anchor.y+fy*(plane?27.f:19.f)+side*sy,center.z+(plane?15.f:7.5f)};
            Vector3 vel{fx*(plane?-8.f:-3.3f)-side*sx,fy*(plane?-8.f:-3.3f)-side*sy,plane?-13.f:-7.f};
            ENTITY::SET_ENTITY_COORDS(e,pos,FALSE,FALSE,FALSE,FALSE,-1.f);
            ENTITY::SET_ENTITY_ROTATION(e,{plane?-.46f:-.25f,plane?.22f:float(i%3-1)*.26f,a+tau*.5f},2,TRUE);
            ENTITY::SET_ENTITY_INVINCIBLE(e,FALSE);
            ENTITY::FREEZE_ENTITY_POSITION(e,FALSE);
            ENTITY::SET_ENTITY_VELOCITY(e,vel);
            d.launch=t;emit("drop","%d %s t=%.4f yaw=%.3f x=%.3f y=%.3f z=%.3f",i,fleet[d.model].name,t,yaw,pos.x,pos.y,pos.z);
        }
        for(int i=0;i<next;i++){
            Drop& d=pool[i];
            if(d.launch<0||!alive(d.v))continue;
            if(d.blast){
                if(ENTITY::IS_ENTITY_DEAD(d.v)){emit("wreck","%d %s",i,fleet[d.model].name);d.launch=-1;}
                continue;
            }
            if(!d.shown&&ENTITY::IS_ENTITY_ON_SCREEN(d.v)){d.shown=true;seen++;emit("visible","%d",i);}
            if(d.impact<0&&t-d.launch>.12&&ENTITY::HAS_ENTITY_COLLIDED_WITH_ANYTHING(d.v)){
                d.impact=t; hits++;emit("collision","%d %s",i,fleet[d.model].name);
            }
            if((d.impact>=0&&t-d.impact>.14)||t-d.launch>1.52){
                bool dead=ENTITY::IS_ENTITY_DEAD(d.v);
                if(!dead)VEHICLE::EXPLODE_VEHICLE(d.v,TRUE,FALSE,Entity{});
                d.blast=true;exploded++;
                emit("explosion","%d %s collision=%d already_destroyed=%d",i,fleet[d.model].name,d.impact>=0,dead);
            }
        }
        WAIT(0);
    }
    emit("end","shots_observed=%d visible=%d impacts=%d explosion_events=%d",shots,seen,hits,exploded);
}
void scriptMain(){
    char path[MAX_PATH]{};auto n=GetEnvironmentVariableA("LARP_DOWNTOWN_STRESS",path,sizeof(path));
    if(n && n<sizeof(path)){
        root=std::string(path)+"\\";
        logfile=_fsopen((root+"events.csv").c_str(),"w",_SH_DENYNO);
        if(logfile){
            fputs("qpc,event,detail\n",logfile);
            run();fclose(logfile);
        }
    }
    for(;;) WAIT(1000);
}
}
BOOL APIENTRY DllMain(HMODULE mod,DWORD why,LPVOID){
    if(why==DLL_PROCESS_ATTACH)scriptRegister(mod,scriptMain);
    if(why==DLL_PROCESS_DETACH)scriptUnregister(mod);
    return TRUE;
}
