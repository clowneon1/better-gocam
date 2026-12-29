// @ts-nocheck -- one long drawing, moved over from the design preview
/** The sample picture: a dim room with a person at a desk. Drawn, so nobody's photo is needed. */
export function drawDesk(scene: HTMLCanvasElement) {
scene.width = 1920; scene.height = 1080;
const c = scene.getContext('2d');
const G=(x0,y0,x1,y1,...s)=>{const g=c.createLinearGradient(x0,y0,x1,y1);s.forEach(([p,k])=>g.addColorStop(p,k));return g},R=(x,y,r,...s)=>{const g=c.createRadialGradient(x,y,0,x,y,r);s.forEach(([p,k])=>g.addColorStop(p,k));return g},box=(x,y,w,h,r,f)=>{c.fillStyle=f;c.beginPath();c.roundRect(x,y,w,h,r);c.fill()},el=(x,y,a,b,f,t=0)=>{c.fillStyle=f;c.beginPath();c.ellipse(x,y,a,b,t,0,7);c.fill()};
c.fillStyle=G(0,0,1920,900,[0,'#6d5a49'],[.55,'#5a4c42'],[1,'#3a3536']);c.fillRect(0,0,1920,1080);
box(120,90,430,520,10,'#2c2a30');box(140,110,390,480,4,G(0,110,0,590,[0,'#33415e'],[.7,'#6b6076'],[1,'#a77f69']));c.fillStyle='#2c2a30';c.fillRect(328,110,14,480);c.fillRect(140,340,390,12);
for(let i=0;i<14;i++)box(150+i*28,520-((i*53)%90),24,75+((i*53)%90),0,'#262a3c');
box(1290,300,520,18,4,'#33261f');box(1290,560,520,18,4,'#33261f');
['#8d3b34','#c99a4b','#3f6370','#d8c7a8','#51684a','#8b5a7b','#2f4257','#b86f3c'].forEach((k,i)=>box(1315+i*38,300-150-(i*37%46),32,150+(i*37%46),3,k));
el(1700,262,46,46,'#d8c9b4');box(1680,225,40,75,8,'#a58a70');[[1360,470],[1395,440],[1330,430],[1375,410],[1420,465]].forEach(([x,y],i)=>el(x,y,50,17,['#4f7a4c','#5d8d57','#41683f'][i%3],i*.9-1.2));box(1335,490,90,70,10,'#b9664a');
['#7d8f9b','#c7a35a','#a5544b','#4d5d52'].forEach((k,i)=>box(1520+i*62,560-62-i%2*16,52,62+i%2*16,3,k));
c.fillStyle=R(1630,180,720,[0,'rgba(255,190,110,.5)'],[1,'rgba(255,190,110,0)']);c.fillRect(0,0,1920,1080);
box(660,560,600,560,120,'#1e1d22');box(690,590,540,500,100,'#2a2930');
c.fillStyle=G(600,700,1320,1080,[0,'#3c5674'],[.5,'#46658a'],[1,'#2a3d55']);c.beginPath();c.moveTo(560,1080);c.bezierCurveTo(580,850,740,800,860,770);c.lineTo(1060,770);c.bezierCurveTo(1180,800,1340,850,1360,1080);c.fill();
c.strokeStyle='#2b3f58';c.lineWidth=10;c.beginPath();c.moveTo(860,772);c.quadraticCurveTo(960,880,1060,772);c.stroke();
c.fillStyle=G(0,640,0,850,[0,'#8f5d43'],[1,'#b67b5b']);c.beginPath();c.moveTo(880,640);c.lineTo(872,775);c.quadraticCurveTo(960,860,1048,775);c.lineTo(1040,640);c.fill();
el(960,500,172,215,'#2a1d18');el(800,520,28,46,'#a76f51');el(1120,520,28,46,'#a76f51');
c.fillStyle=G(800,400,1130,700,[0,'#b98062'],[.5,'#d09a78'],[1,'#c18a69']);c.beginPath();c.ellipse(960,530,158,196,0,0,7);c.fill();
c.fillStyle='#2a1d18';c.beginPath();c.moveTo(796,500);c.bezierCurveTo(780,300,900,262,985,270);c.bezierCurveTo(1110,275,1150,380,1124,500);c.bezierCurveTo(1110,430,1080,400,1030,392);c.bezierCurveTo(960,420,850,400,796,500);c.fill();
[[892,1],[1028,-1]].forEach(([x,d])=>{el(x,530,27,15,'#f1e6dc');el(x+2,530,13,13,'#3a261c');el(x+6,525,4,4,'#fff');c.strokeStyle='#2a1d18';c.lineWidth=11;c.lineCap='round';c.beginPath();c.moveTo(x-34,492+d*3);c.quadraticCurveTo(x,476,x+34,492-d*3);c.stroke()});
c.strokeStyle='#9d6a4e';c.lineWidth=8;c.beginPath();c.moveTo(962,545);c.quadraticCurveTo(985,600,950,602);c.stroke();c.strokeStyle='#8b4a3f';c.lineWidth=10;c.beginPath();c.moveTo(905,652);c.quadraticCurveTo(962,692,1020,648);c.stroke();
c.strokeStyle='#17171b';c.lineWidth=30;c.beginPath();c.arc(960,480,188,Math.PI*1.02,Math.PI*1.98);c.stroke();box(752,460,56,130,26,'#17171b');box(1112,460,56,130,26,'#17171b');box(762,480,14,90,7,'#d9483c');box(1144,480,14,90,7,'#d9483c');
c.globalCompositeOperation='soft-light';c.fillStyle=R(780,600,420,[0,'rgba(120,170,255,.6)'],[1,'rgba(120,170,255,0)']);c.fillRect(0,0,1920,1080);c.fillStyle=R(1190,640,330,[0,'rgba(0,0,0,.45)'],[1,'rgba(0,0,0,0)']);c.fillRect(0,0,1920,1080);c.globalCompositeOperation='source-over';
c.fillStyle=R(960,520,1250,[0,'rgba(0,0,0,0)'],[.55,'rgba(0,0,0,.1)'],[1,'rgba(0,0,0,.6)']);c.fillRect(0,0,1920,1080);
const d=c.getImageData(0,0,1920,1080),a=d.data;for(let i=0;i<a.length;i+=4){const n=(Math.random()-.5)*9;a[i]=a[i]*.86+n;a[i+1]=a[i+1]*.8+n;a[i+2]=a[i+2]*.74+n}c.putImageData(d,0,0)
}
